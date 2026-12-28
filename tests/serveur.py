"""Two loopback-only fixtures for the optional GVFS integration test."""
import io
import os
from pathlib import Path
import socket
import stat
import sys
import time
from threading import Event

HOME = Path(os.environ["HOME"])
DATA = b"exemple Calypso\n"

STARTED = int(time.time())


def ftp():
    from pyftpdlib.authorizers import DummyAuthorizer
    from pyftpdlib.handlers import FTPHandler
    from pyftpdlib.servers import FTPServer

    root = HOME / "site"
    folder = root / "dossier"
    folder.mkdir(parents=True)
    (folder / "document.txt").write_bytes(DATA)
    for i in range(1024):
        (folder / f"note-{i}.txt").touch()
    auth = DummyAuthorizer()
    auth.add_user("camille", "demo", str(root), perm="elradfmwMT")
    FTPHandler.authorizer = auth
    server = FTPServer(("127.0.0.1", 0), FTPHandler)
    (HOME / "port").write_text(str(server.socket.getsockname()[1]))
    server.serve_forever()


def sftp():
    import paramiko

    class Login(paramiko.ServerInterface):
        def get_allowed_auths(self, username):
            return "password"

        def check_auth_password(self, username, password):
            if (username, password) == ("camille", "demo"):
                return paramiko.AUTH_SUCCESSFUL
            return paramiko.AUTH_FAILED

        def check_channel_request(self, kind, chanid):
            if kind == "session":
                return paramiko.OPEN_SUCCEEDED
            return paramiko.OPEN_FAILED_ADMINISTRATIVELY_PROHIBITED

    class Virtual(paramiko.SFTPServerInterface):
        def stat(self, path):
            path = self.canonicalize(path)
            if path not in ("/", "/dossier", "/dossier/document.txt"):
                return paramiko.SFTP_NO_SUCH_FILE
            attr = paramiko.SFTPAttributes()
            attr.filename = path.split("/")[-1]
            attr.st_uid = attr.st_gid = 0
            # Une date fixe : Calypso refuse une source modifiée pendant la copie.
            attr.st_atime = attr.st_mtime = STARTED
            if path.endswith(".txt"):
                attr.st_mode = stat.S_IFREG | 0o444
                attr.st_size = len(DATA)
            else:
                attr.st_mode = stat.S_IFDIR | 0o555
                attr.st_size = 0
            return attr

        lstat = stat

        def list_folder(self, path):
            if path == "/":
                return [self.stat("/dossier")]
            if path.rstrip("/") == "/dossier":
                return [self.stat("/dossier/document.txt")]
            return paramiko.SFTP_NO_SUCH_FILE

        def open(self, path, flags, attr):
            if path != "/dossier/document.txt" or flags & (os.O_WRONLY | os.O_RDWR):
                return paramiko.SFTP_PERMISSION_DENIED
            handle = paramiko.SFTPHandle(flags)
            handle.readfile = io.BytesIO(DATA)
            handle.stat = lambda: self.stat(path)
            return handle

    key = paramiko.RSAKey.generate(2048)
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
        (HOME / "known_hosts").write_text(
            f"[127.0.0.1]:{port} {key.get_name()} {key.get_base64()}\n"
        )
        sock.listen(4)
        (HOME / "port").write_text(str(port))
        sessions = []
        while True:
            conn, _ = sock.accept()
            transport = paramiko.Transport(conn)
            sessions.append(transport)
            transport.add_server_key(key)
            transport.set_subsystem_handler("sftp", paramiko.SFTPServer, Virtual)
            transport.start_server(server=Login(), event=Event())


if __name__ == "__main__":
    {"ftp": ftp, "sftp": sftp}[sys.argv[1]]()
