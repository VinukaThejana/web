locals {
  required_env = {
    ENVIRONMENT                  = var.environment
    DB_URL                       = var.db_url
    DB_SCHEMA                    = var.db_schema
    REDIS_URL                    = var.redis_url
    REDIS_SCHEMA                 = var.redis_schema
    RESEND_API_KEY               = var.resend_api_key
    DOMAIN                       = var.domain
    RESEND_AUDIENCE_ID           = var.resend_audience_id
    TURNSTILE_SITE_KEY           = var.turnstile_site_key
    TURNSTILE_SITE_SECRET        = var.turnstile_site_secret
    API_TOKEN                    = var.api_token
    CLIENT_IP_HMAC_KEY           = var.client_ip_hmac_key
    CLOUDFLARE_ACCESS_KEY_ID     = var.cloudflare_access_key_id
    CLOUDFLARE_ACCESS_KEY_SECRET = var.cloudflare_access_key_secret
    CLOUDFLARE_ENDPOINT          = var.cloudflare_endpoint
    CLOUDFLARE_BUCKET_NAME       = var.cloudflare_bucket_name
  }

  # The app treats a set-but-empty variable differently from an unset one, so optional
  # variables left at "" are dropped from the environment instead of being passed empty.
  optional_env = {
    ORIGIN_SECRET                 = var.origin_secret
    ADMIN_SETUP_TOKEN             = var.admin_setup_token
    CHAT_TICKET_KEY               = var.chat_ticket_key
    CLOUDFLARE_ZONE_ID            = var.cloudflare_zone_id
    CLOUDFLARE_API_TOKEN          = var.cloudflare_api_token
    CLOUDFLARE_ACCOUNT_ID         = var.cloudflare_account_id
    CLOUDFLARE_ANALYTICS_SITE_TAG = var.cloudflare_analytics_site_tag
    CLOUDINARY_CLOUD_NAME         = var.cloudinary_cloud_name
    CLOUDINARY_API_KEY            = var.cloudinary_api_key
    CLOUDINARY_API_SECRET         = var.cloudinary_api_secret
    GEMINI_API_KEY                = var.gemini_api_key
    GCLOUD_GEOCODING_API_KEY      = var.gcloud_geocoding_api_key
  }

  env_vars = merge(local.required_env, { for k, v in local.optional_env : k => v if v != "" })

  # Passed unchanged to every regional module.
  function = {
    role_arn             = aws_iam_role.lambda_global.arn
    zip_path             = var.lambda_zip
    zip_hash             = filebase64sha256(var.lambda_zip)
    env_vars             = local.env_vars
    timeout              = var.lambda_timeout
    memory_size          = var.lambda_memory_size
    reserved_concurrency = var.lambda_reserved_concurrency
    log_retention_days   = var.log_retention_days
    alarm_email          = var.alarm_email
  }
}

# --- Providers ---

provider "aws" {
  alias  = "us_east"
  region = "us-east-1"
}

provider "aws" {
  alias  = "ap_south"
  region = "ap-southeast-1"
}

# eu_central and ap_south_2 no longer host anything. Terraform still needs them to destroy
# the old regions' resources; remove both after that apply.
provider "aws" {
  alias  = "eu_central"
  region = "eu-central-1"
}

provider "aws" {
  alias  = "ap_south_2"
  region = "ap-southeast-2"
}

# --- IAM role (global, shared by every region) ---

data "aws_iam_policy_document" "lambda_assume" {
  statement {
    actions = ["sts:AssumeRole"]
    principals {
      type        = "Service"
      identifiers = ["lambda.amazonaws.com"]
    }
  }
}

resource "aws_iam_role" "lambda_global" {
  provider           = aws.us_east
  name               = "portfolio-lambda-role"
  assume_role_policy = data.aws_iam_policy_document.lambda_assume.json
}

resource "aws_iam_role_policy_attachment" "lambda_basic" {
  provider   = aws.us_east
  role       = aws_iam_role.lambda_global.name
  policy_arn = "arn:aws:iam::aws:policy/service-role/AWSLambdaBasicExecutionRole"
}

# --- Region ---
# One region, next to the data: Postgres (Neon) and Redis (Upstash) are both in
# ap-southeast-1, and Cloudflare caches public pages at the edge, so the Lambda only
# serves cache misses, admin and forms. Module names are the region with `-` replaced
# by `_`; `just deploy-region` relies on that.

module "ap_southeast_1" {
  source    = "./modules/region"
  providers = { aws = aws.ap_south }
  config    = local.function
}

# --- Outputs ---

output "function_url" {
  description = "URL of the `live` alias. The Cloudflare Worker must forward to this."
  value       = module.ap_southeast_1.function_url
}

output "unqualified_function_url" {
  description = "Legacy URL serving $LATEST; remove once the Worker uses `function_url`."
  value       = module.ap_southeast_1.unqualified_function_url
}

output "live_version" {
  description = "Version the `live` alias points at."
  value       = module.ap_southeast_1.live_version
}
