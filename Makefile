.PHONY: check fmt clippy test build install dev

# Everything CI would run. The server has two shapes — with and without
# the dev-login feature — and both must build, lint and pass.
check: fmt clippy test

fmt:
	cargo fmt --check

clippy:
	cargo clippy --all-targets -- -D warnings
	cargo clippy --all-targets --features nit-server/dev-login -- -D warnings

test:
	cargo test
	cargo test --features nit-server/dev-login

build:
	cargo build --release

# The nit CLI, into ~/.cargo/bin.
install:
	cargo install --path crates/nit

# A local server with dev sign-in: type any email. Loopback only.
dev:
	NIT_AUTH=dev-trust cargo run -p nit-server --features dev-login
