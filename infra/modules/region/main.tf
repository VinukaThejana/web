# One region's copy of the site: the Lambda function, its `live` alias and function URLs,
# its log group, and error/throttle alarms. The root module instantiates it once per
# regional provider.

terraform {
  required_providers {
    aws = {
      source = "hashicorp/aws"
    }
  }
}

variable "config" {
  description = "Settings shared by every region (built in the root module's `local.function`)."
  type = object({
    role_arn             = string
    zip_path             = string
    zip_hash             = string
    env_vars             = map(string)
    timeout              = number
    memory_size          = number
    reserved_concurrency = number
    log_retention_days   = number
    alarm_email          = string
  })
}

locals {
  name = "portfolio"
}

# Lambda creates this group on first invocation, so in a region that has served traffic it
# already exists and must be imported before the first apply (see the owner steps).
resource "aws_cloudwatch_log_group" "this" {
  name              = "/aws/lambda/${local.name}"
  retention_in_days = var.config.log_retention_days
}

resource "aws_lambda_function" "this" {
  function_name = local.name
  role          = var.config.role_arn

  filename         = var.config.zip_path
  source_code_hash = var.config.zip_hash
  handler          = "bootstrap"
  runtime          = "provided.al2023"
  architectures    = ["arm64"]

  timeout                        = var.config.timeout
  memory_size                    = var.config.memory_size
  reserved_concurrent_executions = var.config.reserved_concurrency

  # Every code or configuration change publishes an immutable version, which the `live`
  # alias points at. Rolling back means moving the alias (`just rollback`).
  publish = true

  environment {
    variables = var.config.env_vars
  }

  depends_on = [aws_cloudwatch_log_group.this]
}

# Terraform points this at the newest published version on every apply, so a manual
# rollback holds only until the next deploy.
resource "aws_lambda_alias" "live" {
  name             = "live"
  function_name    = aws_lambda_function.this.function_name
  function_version = aws_lambda_function.this.version
}

# Cloudflare's origin. Public on purpose: the app rejects requests without the
# `x-origin-secret` header once ORIGIN_SECRET is set.
resource "aws_lambda_function_url" "live" {
  function_name      = aws_lambda_function.this.function_name
  qualifier          = aws_lambda_alias.live.name
  authorization_type = "NONE"
}

# The pre-alias URL, which always serves $LATEST and so ignores rollbacks. It is kept only so
# Cloudflare keeps working until its origin is switched to the `live` URL; remove it after.
resource "aws_lambda_function_url" "unqualified" {
  function_name      = aws_lambda_function.this.function_name
  authorization_type = "NONE"
}

# --- Alarms ---

resource "aws_sns_topic" "alarms" {
  name = "${local.name}-alarms"
}

# AWS emails a confirmation link; alarms are not delivered until it is clicked.
resource "aws_sns_topic_subscription" "email" {
  topic_arn = aws_sns_topic.alarms.arn
  protocol  = "email"
  endpoint  = var.config.alarm_email
}

# Fires when any invocation errors or is throttled within a 5-minute window. The
# FunctionName dimension aggregates all versions and aliases.
resource "aws_cloudwatch_metric_alarm" "this" {
  for_each = toset(["Errors", "Throttles"])

  alarm_name          = "${local.name}-${lower(each.key)}"
  namespace           = "AWS/Lambda"
  metric_name         = each.key
  dimensions          = { FunctionName = aws_lambda_function.this.function_name }
  statistic           = "Sum"
  period              = 300
  evaluation_periods  = 1
  threshold           = 0
  comparison_operator = "GreaterThanThreshold"
  treat_missing_data  = "notBreaching"
  alarm_actions       = [aws_sns_topic.alarms.arn]
}

output "function_url" {
  description = "URL serving the `live` alias; Cloudflare's origin."
  value       = aws_lambda_function_url.live.function_url
}

output "unqualified_function_url" {
  description = "Legacy URL serving $LATEST; remove once Cloudflare uses `function_url`."
  value       = aws_lambda_function_url.unqualified.function_url
}

output "live_version" {
  description = "Version the `live` alias points at after this apply."
  value       = aws_lambda_alias.live.function_version
}
