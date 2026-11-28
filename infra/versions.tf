terraform {
  # 1.10 is the first release with S3-native state locking (`use_lockfile`).
  required_version = ">= 1.10"

  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 6.0"
    }
  }

  # Remote state, encrypted at rest and locked with a lock file next to the state object.
  # Partial configuration: bucket, key and region come from `-backend-config` at init time
  # (`just init` locally, the deploy workflow in CI), so no bucket names live in the repo.
  backend "s3" {
    encrypt      = true
    use_lockfile = true
  }
}
