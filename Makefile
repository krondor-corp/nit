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

# nit into ~/.cargo/bin. A daemon that is running is the old binary until
# it is restarted, so restart it if there is one.
install:
	cargo install --path crates/nit
	@if nit daemon status 2>/dev/null | grep -q '^running'; then nit daemon restart; fi

# The dev loop: the daemon in the foreground, restarted when its source
# changes.
dev:
	./bin/dev
