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

# The nit CLI, into ~/.cargo/bin.
install:
	cargo install --path crates/nit

# The dev loop: the server, restarted when its source changes.
dev:
	./bin/dev
