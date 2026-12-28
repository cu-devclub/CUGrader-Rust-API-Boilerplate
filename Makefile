.PHONY: help build run test test-unit test-integration fmt lint trivy pre-commit docker-build compose-dev compose-down clean

APP_NAME := cugrader-api

help: ## Display this help screen
	@awk 'BEGIN {FS = ":.*##"; printf "\nUsage:\n  make \033[36m<target>\033[0m\n\nTargets:\n"} /^[a-zA-Z_-]+:.*?##/ { printf "  \033[36m%-20s\033[0m %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

build: ## Build the release binary (target/release/cugrader-api)
	cargo build --release --locked

run: ## Run the API service locally
	cargo run

test: ## Run all tests (Postgres tests run when DATABASE_URL is set)
	cargo test

test-unit: ## Run unit tests only
	cargo test --lib --bins

test-integration: ## Run integration tests only
	cargo test --test '*'

fmt: ## Format the code
	cargo fmt --all

lint: ## Check formatting and run clippy
	cargo fmt --all --check
	cargo clippy --all-targets -- -D warnings

trivy: ## Scan repository vulnerabilities and misconfigurations using Trivy
	trivy fs --severity HIGH,CRITICAL --scanners vuln,misconfig,secret --skip-dirs target --ignorefile .trivyignore.yaml .

pre-commit: ## Run all pre-commit hooks
	pre-commit run --all-files

docker-build: ## Build the production Docker image
	docker build -t $(APP_NAME):latest .

compose-dev: ## Start Docker Compose services
	docker compose up -d --build

compose-down: ## Stop Docker Compose services and delete their volumes
	docker compose down -v

clean: ## Clean build artifacts
	cargo clean
