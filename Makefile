.PHONY: check fmt clippy test check-web web build install dev

WEB := crates/nit-server/web

# Everything CI would run. The server has two shapes — with and without
# the dev-login feature — and both must build, lint and pass. The web
# client is its own workspace (wasm), checked separately.
check: fmt clippy test check-web

fmt:
	cargo fmt --check

clippy:
	cargo clippy --all-targets -- -D warnings
	cargo clippy --all-targets --features nit-server/dev-login -- -D warnings

test:
	cargo test
	cargo test --features nit-server/dev-login

# The web client: formatted, lint-clean for wasm, and its pure functions
# (the Markdown sanitizer among them) tested on the host.
check-web:
	cd $(WEB) && cargo fmt --check
	cd $(WEB) && cargo clippy --target wasm32-unknown-unknown -- -D warnings
	cd $(WEB) && cargo test

# Build the web client into $(WEB)/dist, which the server embeds
# (ARGS=--release to optimize).
web:
	@command -v trunk >/dev/null 2>&1 || { echo "trunk is not installed. Run: cargo install trunk" >&2; exit 1; }
	cd $(WEB) && trunk build $(ARGS)

# The release server embeds the client, so the client is built first.
build:
	$(MAKE) web ARGS=--release
	cargo build --release

# The nit CLI, into ~/.cargo/bin.
install:
	cargo install --path crates/nit

# The dev loop: the server and the web client, each rebuilt when its
# source changes, with dev sign-in (type any email; loopback only).
dev:
	./bin/dev
