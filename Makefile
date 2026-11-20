.PHONY: check fmt clippy test build install dev

# Everything CI would run.
check: fmt clippy test

fmt:
	cargo fmt --check

clippy:
	cargo clippy --all-targets -- -D warnings

test:
	cargo test

build:
	cargo build --release

# The nit CLI and nit-server, into ~/.cargo/bin.
install:
	cargo install --path crates/nit
	cargo install --path crates/nit-server

# The dev loop: the server, restarted when its source changes.
dev:
	./bin/dev
