.PHONY: check fmt clippy test migrations web web-check build install dev docs docs-build

# Everything CI runs.
check: fmt clippy migrations test web-check

fmt:
	cargo fmt --check

clippy:
	cargo clippy --all-targets -- -D warnings

test:
	cargo test

# A released migration is never changed: see bin/check-migrations.
migrations:
	./bin/check-migrations

# The web app (crates/nit-web, its own workspace): built by Trunk into
# crates/nit-web/dist, which the daemon embeds. Build it before nit, or
# nit says it has no app. Needs trunk (`cargo install trunk --locked`).
web:
	cd crates/nit-web && trunk build --release

# Its fmt, clippy (for wasm, as it runs) and tests (natively).
web-check:
	cd crates/nit-web && cargo fmt --check
	cd crates/nit-web && cargo clippy --target wasm32-unknown-unknown -- -D warnings
	cd crates/nit-web && cargo test

build: web
	cargo build --release

# nit into cargo's bin directory. A daemon that is running is the old
# binary until it is restarted: one in the background is restarted here,
# by the nit just installed (not whichever `nit` is first on PATH); one
# in the foreground is left to whoever runs it, and said to be.
BIN := $(or $(CARGO_INSTALL_ROOT),$(CARGO_HOME),$(HOME)/.cargo)/bin
install: web
	# --locked: Cargo.lock holds Apalis's crates at versions that work
	# together (see Cargo.toml); without it they are resolved afresh.
	cargo install --locked --path crates/nit
	@$(BIN)/nit --version
	@$(BIN)/nit daemon restart --if-running

# The doc site (wiki/): served at http://localhost:4000, rebuilt as it
# changes; or built into wiki/_site.
docs:
	cd wiki && bundle install --quiet && bundle exec jekyll serve --livereload

docs-build:
	cd wiki && bundle install --quiet && bundle exec jekyll build

# The dev loop: the daemon in the foreground, restarted when its source
# changes.
dev:
	./bin/dev
