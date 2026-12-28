# Calypso

Calypso is a Linux file manager that shows two folders side by side. Browse photos in one folder, open a backup folder in the other, and copy the pictures you want to keep. You can also find duplicates, rename a batch of files, or compare folders before you sync them.

**[Download Calypso for Linux](https://github.com/Antidote1911/calypso/releases/latest)** · [Technical README](README-technical.md) · [Guide détaillé en français](README.fr.md)

![Calypso showing photo thumbnails on the left and a backup folder on the right, with Cove.png selected for copying](docs/calypso.png)

## Open Calypso

1. On the [latest release page](https://github.com/Antidote1911/calypso/releases/latest), download the file ending in **.AppImage** for a 64-bit Intel or AMD PC.
2. Right-click the file, open **Properties → Permissions**, and allow it to run as a program.
3. Double-click the file to start Calypso. You can keep using your usual file manager.

Calypso starts in French. To switch to English, press **Ctrl+Alt+P**, choose **English** under **Langue / Language**, click **OK**, then restart Calypso. Some messages still appear in French.

On Packarch, you can also install **calypso** from the Packarch repository.

When Calypso runs as root, a red banner stays visible above the file panes and the viewer. The window title also includes **[ROOT]**. Programs you open from this window may inherit root privileges.

To change the default application for a file type, select a file and press **Alt+Enter**, then choose **General → Open with → Edit…**. Double-clicking a `.sh` file opens it in your default application. To run an executable script, right-click it and choose **Open → Run**.

## Copy your first file

Open the destination folder on the right. On the left, select a file such as **Cove.png** in the screenshot. The blue path bar shows which side you’re working in.

Click **Copy** or press **F5** to put a copy in the other folder. **Move** or **F6** moves the original. Transfers start immediately by default, so check the other folder first. Press **Ctrl+J** to follow progress or pause a transfer.

## Useful shortcuts

| To do this | Press |
| --- | --- |
| Switch between folders | **Tab** |
| Preview a selected file | **F3** |
| Filter the current folder by name | **Ctrl+F** |
| Search inside subfolders | **Ctrl+Shift+F** |
| Find duplicate files | **Ctrl+Shift+D** |
| Rename several files at once | **Ctrl+M** |
| Compare folders before syncing | **Ctrl+Shift+S** |
| See the version and shortcuts | **F1** |

If Calypso won’t start or a preview is missing, see the [technical README](README-technical.md). To [report a problem](https://github.com/Antidote1911/calypso/issues), include your Linux distribution, the version shown by **F1**, and the steps that led to the problem.
