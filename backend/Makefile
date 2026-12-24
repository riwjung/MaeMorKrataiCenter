# Backend task runner. This Makefile is the single entry point for every backend command.
# Run `make` or `make help` to list targets. Full guideline: docs/deployment.md
#
# Conventions
#   ENV      environment name: dev | staging | prod   (cf-* and create-user targets)
#   SERVICE  admin | client                           (cf-secret)
#   NAME     secret name                              (cf-secret)
# Targets marked [CLOUD] change real Cloudflare state; they confirm first.

.DEFAULT_GOAL := help
SHELL := /bin/bash

.PHONY: help check test build-admin build-client dev-admin dev-client \
	test-d1 migrate-local migrate-staging migrate-prod create-user \
	seed-build seed-local seed-staging seed-prod \
	cf-whoami cf-bootstrap cf-secret cf-dry-run deploy-staging deploy-prod
.PHONY: test-d1-read smoke-local test-d1-write smoke-admin-local

help: ## List all targets
	@awk 'BEGIN {FS = ":.*## "} /^[a-zA-Z0-9_-]+:.*## / {printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}' $(MAKEFILE_LIST)

# ---- Verify & build ---------------------------------------------------------

check: ## Type-check Workers for wasm32
	cargo check --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked

test: ## Run all tests
	cargo test --workspace

# D1-level tests: real SQL on isolated local D1 state under target/tmp/d1 (never the dev DB, never remote).
# Install Wrangler with npm ci in backend/admin. Run these ignored tests serially.
test-d1: ## Run D1-level SQL tests on local D1 via wrangler (A2, scenario 27, client SQL)

# CI runs test-d1 as three parallel shards (backend-ci.yml): test-d1-write, test-d1-knowledge-admin
# and test-d1-rest. Each one takes about 20 minutes or less. Together they cover exactly the test-d1 prerequisites.
test-d1: test-d1-seed

.PHONY: test-d1-seed test-d1-rest
test-d1-seed: ## Run the seed-build D1 checks on local D1
	cargo test -p seed-build --test d1 -- --ignored --test-threads=1

# Runs the client master-data SQL (client/src/adapters/d1_master_data.rs) through the production
# parse code on an isolated local D1 (target/tmp/d1/client_master_data_sql, via the d1-local
# crate) with the real migrations and seed. It uses the installed local Wrangler.
test-d1-read: seed-build ## Run the client master-data SQL against a real local D1 (SQLite)
	cargo test -p backend-client --test d1_master_data_sql -- --ignored --test-threads=1

test-d1: test-d1-read

# Runs the admin master-data SQL (admin read batches, anchored write batch, daily bump, error
# classification) on isolated local D1 under target/tmp/d1 through the d1-local crate, with
# the real migrations and seed. Plans p2, p3 and p4 add their modules to the same binary.
test-d1-write: seed-build ## Run the admin master-data SQL against a real local D1 (SQLite)
	cargo test -p backend-admin --test d1_write -- --ignored --test-threads=1

test-d1: test-d1-write

# Release storage checks run only on isolated local D1 with the pinned Wrangler.
.PHONY: test-d1-knowledge
test-d1-knowledge: ## Run Engine A release storage and local preview tests
	cargo test --locked -p knowledge-local -- --ignored --test-threads=1

test-d1: test-d1-knowledge

# Admin knowledge release store (SPEC-003c p3) on isolated local D1: the production
# SqlKnowledgeStore over LocalSql (literal SQL through the d1-local crate).
.PHONY: test-d1-knowledge-admin
test-d1-knowledge-admin: ## Run the admin knowledge release store against a real local D1 (SQLite)
	cargo test --locked -p backend-admin --test d1_knowledge -- --ignored --test-threads=1

test-d1: test-d1-knowledge-admin

# Owner reading list and trace statements (SPEC-003c p5) on isolated local D1, one database per test.
.PHONY: test-d1-readings-admin
test-d1-readings-admin: ## Run the owner reading list and trace SQL against a real local D1 (SQLite)
	cargo test --locked -p backend-admin --test d1_readings -- --ignored --test-threads=1

test-d1: test-d1-readings-admin

build-admin: ## Build the admin Worker bundle
	cd admin && worker-build --release

build-client: ## Build the client Worker bundle
	cd client && worker-build --release

# ---- Local dev --------------------------------------------------------------

dev-admin: ## Run admin Worker locally (wrangler dev)
	cd admin && npx wrangler dev

dev-client: ## Run client Worker locally (wrangler dev)
	cd client && npx wrangler dev

smoke-local: ## Local smoke test: migrate + seed local D1, run client, curl the master-data GETs
	bash scripts/smoke-master-data.sh

smoke-admin-local: ## Local smoke test: seed local D1, run admin and client, curl every admin master-data write, restore the seed
	bash scripts/smoke-admin-master-data.sh

# Migrations are shared (../migrations) and applied through the admin worker's D1 binding.
migrate-local: ## Apply D1 migrations to local state
	cd admin && npx wrangler d1 migrations apply DB --local

migrate-staging: ## [CLOUD] Apply D1 migrations to staging
	cd admin && npx wrangler d1 migrations apply DB --env staging --remote

migrate-prod: ## [CLOUD] Apply D1 migrations to prod
	cd admin && npx wrangler d1 migrations apply DB --env prod --remote

# Seed (D07): seed/*.json -> seed/build/seed.sql (one upsert per row, parents first), then wrangler --file.
# The upsert returns seeded rows to their seed values (admin edits to them are lost) and leaves
# other rows alone. Run the matching migrate-* target first.
seed-build: ## Validate seed/*.json and write seed/build/seed.sql (fails on a dropped field)
	cargo run -q -p seed-build -- --seed-dir=seed --out=seed/build/seed.sql

seed-local: seed-build ## Upsert the seed into local D1 (run make migrate-local first)
	cd admin && npx wrangler d1 execute DB --local --file ../seed/build/seed.sql

seed-staging: seed-build ## [CLOUD] Upsert the seed into staging D1 (overwrites admin edits to seeded rows)
	@cd admin && npx wrangler whoami
	@read -r -p "Upsert seed/build/seed.sql into STAGING D1 in the account above? Seeded rows are overwritten. [y/N] " ok; \
		[[ "$$ok" == "y" || "$$ok" == "Y" ]] || { echo aborted; exit 1; }
	cd admin && npx wrangler d1 execute DB --env staging --remote --file ../seed/build/seed.sql

seed-prod: seed-build ## [CLOUD] Upsert the seed into prod D1 (overwrites admin edits to seeded rows)
	@cd admin && npx wrangler whoami
	@read -r -p "Upsert seed/build/seed.sql into PROD D1 in the account above? Seeded rows are overwritten. [y/N] " ok; \
		[[ "$$ok" == "y" || "$$ok" == "Y" ]] || { echo aborted; exit 1; }
	cd admin && npx wrangler d1 execute DB --env prod --remote --file ../seed/build/seed.sql

# Runs from admin/: the CLI reads admin/.dev.vars (dev pepper) and calls `wrangler d1 execute DB`, which needs admin/wrangler.toml.
create-user: ## Create a user. Usage: make create-user EMAIL=a@b.com ROLE=owner ENV=dev
	cd admin && cargo run --manifest-path ../tools/create-user/Cargo.toml -- --email=$(EMAIL) --role=$(ROLE) --env=$(or $(ENV),dev)

# ---- Cloudflare setup & deploy ---------------------------------------------

cf-whoami: ## Show the logged-in Cloudflare account (login first: npx wrangler login)
	cd admin && npx wrangler whoami

cf-bootstrap: ## [CLOUD] One-time: create D1 + R2 for ENV=staging|prod
	@case "$(ENV)" in staging|prod) ;; *) echo "usage: make cf-bootstrap ENV=staging|prod"; exit 2;; esac
	@cd admin && npx wrangler whoami
	@read -r -p "Create D1 + R2 resources for '$(ENV)' in the account above? [y/N] " ok; \
		[[ "$$ok" == "y" || "$$ok" == "Y" ]] || { echo aborted; exit 1; }
	cd admin && npx wrangler d1 create maemorkratai-db-$(ENV)
	cd admin && npx wrangler r2 bucket create maemorkratai-public-$(ENV)
	cd admin && npx wrangler r2 bucket create maemorkratai-private-$(ENV)
	@echo
	@echo "Next: paste the printed D1 database_id into admin/wrangler.toml and client/wrangler.toml (env.$(ENV)),"
	@echo "then: make cf-secret (see docs/deployment.md), make migrate-$(ENV), make deploy-$(ENV)."

cf-secret: ## [CLOUD] Set a Worker secret. Usage: make cf-secret SERVICE=admin NAME=PASSWORD_PEPPER ENV=staging
	@case "$(SERVICE)" in admin|client) ;; *) echo "usage: make cf-secret SERVICE=admin|client NAME=<SECRET> ENV=staging|prod"; exit 2;; esac
	@test -n "$(NAME)" || { echo "NAME is required"; exit 2; }
	@case "$(ENV)" in staging|prod) ;; *) echo "ENV must be staging or prod"; exit 2;; esac
	cd $(SERVICE) && npx wrangler secret put $(NAME) --env $(ENV)

cf-dry-run: ## Bundle both Workers for ENV=staging|prod without deploying (needs no changes in Cloudflare)
	@case "$(ENV)" in staging|prod) ;; *) echo "usage: make cf-dry-run ENV=staging|prod"; exit 2;; esac
	cd admin && npx wrangler deploy --dry-run --env $(ENV) --outdir ../.dry-run/admin-$(ENV)
	cd client && npx wrangler deploy --dry-run --env $(ENV) --outdir ../.dry-run/client-$(ENV)

# Manual deploys (CI uses .github/workflows/backend-deploy.yml). Admin first: it serves the JWKS.
deploy-staging: ## [CLOUD] Deploy admin then client to staging
	cd admin && npx wrangler deploy --env staging
	cd client && npx wrangler deploy --env staging

deploy-prod: ## [CLOUD] Deploy admin then client to prod
	cd admin && npx wrangler deploy --env prod
	cd client && npx wrangler deploy --env prod

.PHONY: test-d1-reading smoke-reading-local smoke-summary-local
test-d1-reading: ## Run customer reading storage, admission and summary-ledger tests on isolated D1
	cargo test --locked -p backend-client --test d1_readings_store -- --ignored --test-threads=1
	cargo test --locked -p backend-client --test d1_readings_admission -- --ignored --test-threads=1
	cargo test --locked -p backend-client --test d1_readings_summary -- --ignored --test-threads=1

test-d1: test-d1-reading

# Everything in test-d1 except the two long admin suites, which CI runs as their own shards.
test-d1-rest: test-d1-seed test-d1-read test-d1-knowledge test-d1-readings-admin test-d1-reading

smoke-reading-local: ## Exercise the customer reading Worker with synthetic loopback services
	python3 scripts/smoke-reading-local.py

smoke-summary-local: ## SPEC-006 summary end to end under wrangler dev, synthetic model (no neurons)
	python3 scripts/smoke-summary-local.py
