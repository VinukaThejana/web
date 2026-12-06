# --- Application environment (required) ---

variable "environment" {
  type = string
}

variable "db_url" {
  type      = string
  sensitive = true
}

variable "db_schema" {
  type = string
}

variable "redis_url" {
  type      = string
  sensitive = true
}

variable "redis_schema" {
  type = string
}

variable "resend_api_key" {
  type      = string
  sensitive = true
}

variable "domain" {
  type = string
}

variable "resend_audience_id" {
  type = string
}

variable "turnstile_site_key" {
  type = string
}

variable "turnstile_site_secret" {
  type      = string
  sensitive = true
}

variable "api_token" {
  description = "Bearer token for the API endpoints."
  type        = string
  sensitive   = true
}

variable "client_ip_hmac_key" {
  description = "Key that verifies the proxy's `x-client-ip-signature` header."
  type        = string
  sensitive   = true
}

variable "cloudflare_access_key_id" {
  type      = string
  sensitive = true
}

variable "cloudflare_access_key_secret" {
  type      = string
  sensitive = true
}

variable "cloudflare_endpoint" {
  type = string
}

variable "cloudflare_bucket_name" {
  type = string
}

# --- Application environment (optional: "" leaves the variable unset on the function) ---

# Set this only AFTER a Cloudflare Transform Rule adds the `x-origin-secret` request header
# with the same value to requests sent to the origin. Once set, the app answers 403 to any
# request without that header, so setting it first takes the site down.
variable "origin_secret" {
  type      = string
  sensitive = true
  default   = ""
}

variable "cloudflare_zone_id" {
  description = "Zone whose cache is purged when content changes. Unset skips purging."
  type        = string
  default     = ""
}

variable "cloudflare_api_token" {
  description = "Cache Purge on the zone and Account Analytics: Read on the account. Unset skips purging and analytics."
  type        = string
  sensitive   = true
  default     = ""
}

variable "cloudflare_account_id" {
  description = "Account whose Web Analytics /api/v1/analytics reports. Unset turns analytics off."
  type        = string
  default     = ""
}

variable "cloudflare_analytics_site_tag" {
  description = "Web Analytics site tag (as the GraphQL API filters by, not the beacon token)."
  type        = string
  default     = ""
}

variable "cloudinary_cloud_name" {
  type    = string
  default = ""
}

variable "cloudinary_api_key" {
  type      = string
  sensitive = true
  default   = ""
}

variable "cloudinary_api_secret" {
  type      = string
  sensitive = true
  default   = ""
}

variable "gemini_api_key" {
  type      = string
  sensitive = true
  default   = ""
}

variable "gcloud_geocoding_api_key" {
  type      = string
  sensitive = true
  default   = ""
}

# --- Function sizing and operations ---

# A variable rather than a constant so `terraform validate` (CI) does not need the build output.
variable "lambda_zip" {
  description = "Deployment package built by `just build` (cargo lambda), relative to infra/."
  type        = string
  default     = "../target/lambda/portfolio/bootstrap.zip"
}

variable "lambda_timeout" {
  description = "Seconds before an invocation is killed."
  type        = number
  default     = 15
}

variable "lambda_memory_size" {
  description = "MB of memory per function; CPU scales with it."
  type        = number
  default     = 512
}

# Caps cost and the load a traffic spike can put on Postgres/Redis. Reserved concurrency is
# carved out of the account's regional limit, which must keep at least 100 unreserved;
# -1 removes the cap.
variable "lambda_reserved_concurrency" {
  description = "Maximum concurrent executions per region (-1 for no cap)."
  type        = number
  default     = 10
}

variable "log_retention_days" {
  description = "CloudWatch Logs retention; must be a value CloudWatch accepts (1, 3, 5, 7, 14, 30, ...)."
  type        = number
  default     = 14
}

variable "alarm_email" {
  description = "Address that receives the Lambda error/throttle alarms."
  type        = string
  sensitive   = true
}

# One-time token for /admin/setup?token=..., which registers the first owner passkey.
# Setup is refused once any admin user exists; clear this after the owner is set up.
variable "admin_setup_token" {
  type      = string
  sensitive = true
  default   = ""
}

# HMAC key for chat tickets: the app signs them, the Cloudflare Worker verifies them (it needs
# the same value as its CHAT_TICKET_KEY secret). Empty = chat disabled.
variable "chat_ticket_key" {
  type      = string
  sensitive = true
  default   = ""
}
