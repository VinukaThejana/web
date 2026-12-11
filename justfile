set dotenv-load

# AWS profile for Terraform and the aws CLI; set AWS_PROFILE to use another.
export AWS_PROFILE := env("AWS_PROFILE", "portfolio")

mod db
mod redis
mod migrate

build:
  ulimit -n 8192 && cargo lambda build --release --arm64 --output-format zip --bin portfolio

# Connects infra/ to the S3 state backend. Needs TF_STATE_BUCKET, TF_STATE_KEY and
# TF_STATE_REGION (e.g. in .env); run once per machine and after backend changes.
init:
  cd infra && terraform init -backend-config="bucket=$TF_STATE_BUCKET" -backend-config="key=$TF_STATE_KEY" -backend-config="region=$TF_STATE_REGION"

plan: build
  cd infra && terraform plan

# Deploys every region; Terraform shows the plan and asks before changing anything.
deploy: build
  cd infra && terraform apply

# Deploys a single region (plus shared resources it depends on), e.g. `just deploy-region ap-southeast-1`.
deploy-region REGION: build
  cd infra && terraform apply -target="module.$(echo '{{REGION}}' | tr - _)"

# Lists a region's published versions, to pick one for `just rollback`.
versions REGION:
  aws lambda list-versions-by-function --function-name portfolio --region '{{REGION}}' --query 'Versions[].[Version, LastModified]' --output table

# Points a region's `live` alias (what the function URL serves) at an earlier version.
# Takes effect immediately; the next deploy moves the alias to the newest version again.
rollback REGION VERSION:
  aws lambda update-alias --function-name portfolio --name live --region '{{REGION}}' --function-version '{{VERSION}}'

tailwind:
  bunx @tailwindcss/cli -i ./public/assets/css/global.css -o ./public/assets/css/styles.css --watch
