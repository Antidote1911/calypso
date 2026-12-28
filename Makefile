PREFIX ?= $(HOME)/.local
export CARGO_TARGET_DIR := $(CURDIR)/target
export CARGO_BUILD_BUILD_DIR := $(CURDIR)/target
export CARGO_BUILD_JOBS ?= 6

.PHONY: build check install
build:
	cargo build --release --locked

check:
	cargo fmt --check
	cargo clippy --locked --all-targets -- -D warnings
	cargo test --locked

install: build
	install -Dm755 target/release/calypso "$(DESTDIR)$(PREFIX)/bin/calypso"
	install -Dm644 packaging/calypso.desktop "$(DESTDIR)$(PREFIX)/share/applications/calypso.desktop"
	install -Dm644 packaging/calypso.svg "$(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/calypso.svg"

.PHONY: check-network
check-network:
	bash tests/reseau.sh

.PHONY: appimage
appimage:
	./packaging/appimage.sh

.PHONY: dist
dist: build
	@set -eu; \
	version=$$(./target/release/calypso --version | cut -d' ' -f2); \
	base=calypso-$$version-linux-$$(uname -m); \
	tar --sort=name --owner=0 --group=0 --numeric-owner --transform="s,^,$$base/," \
	    -czf "target/$$base.tar.gz" .cargo/config.toml .gitignore Cargo.toml Cargo.lock \
	    README.md README-technical.md README.fr.md TODO.md Makefile .github/workflows/release.yml \
	    src langues tests docs packaging target/release/calypso; \
	echo "target/$$base.tar.gz"
