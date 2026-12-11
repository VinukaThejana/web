# PR preview environments. Created only when `preview_enabled` is true (needs `github_repo`).
#
# Terraform owns the `portfolio-preview` function's shell: its log group and settings. The
# preview workflow (.github/workflows/preview.yml) owns everything per PR: the code, the
# environment variables, the published versions, and one `pr-<n>` alias with a public
# function URL for each open PR. That's why code and environment are in `ignore_changes`.
#
# Previews use a separate function, not versions of `portfolio`, because publishing a
# version changes `$LATEST`, which production's legacy unqualified URL serves.

variable "preview_enabled" {
  description = "Create the preview function and the role the preview workflow assumes."
  type        = bool
  default     = false
}

locals {
  preview      = var.preview_enabled ? 1 : 0
  preview_name = "portfolio-preview"
  preview_arns = [
    "arn:aws:lambda:*:${local.account_id}:function:${local.preview_name}",
    "arn:aws:lambda:*:${local.account_id}:function:${local.preview_name}:*",
  ]
}

resource "aws_cloudwatch_log_group" "preview" {
  provider          = aws.ap_south
  count             = local.preview
  name              = "/aws/lambda/${local.preview_name}"
  retention_in_days = 3
}

resource "aws_lambda_function" "preview" {
  provider      = aws.ap_south
  count         = local.preview
  function_name = local.preview_name
  role          = aws_iam_role.lambda_global.arn

  # Only the first apply uses this zip; the workflow uploads each PR's build.
  filename      = var.lambda_zip
  handler       = "bootstrap"
  runtime       = "provided.al2023"
  architectures = ["arm64"]

  timeout     = var.lambda_timeout
  memory_size = var.lambda_memory_size

  # No reserved concurrency: production keeps its own reservation, so a busy preview can't
  # starve it, and reserving more could exceed the account's concurrency limit.

  environment {
    variables = { ENVIRONMENT = "stg" }
  }

  lifecycle {
    ignore_changes = [filename, source_code_hash, environment]

    precondition {
      condition     = var.github_repo != ""
      error_message = "preview_enabled needs github_repo set."
    }
  }

  depends_on = [aws_cloudwatch_log_group.preview]
}

# --- Role for the preview workflow ---

data "aws_iam_policy_document" "github_preview_assume" {
  count = local.preview

  statement {
    actions = ["sts:AssumeRoleWithWebIdentity"]

    principals {
      type        = "Federated"
      identifiers = [aws_iam_openid_connect_provider.github[0].arn]
    }

    condition {
      test     = "StringEquals"
      variable = "token.actions.githubusercontent.com:aud"
      values   = ["sts.amazonaws.com"]
    }

    condition {
      test     = "StringEquals"
      variable = "token.actions.githubusercontent.com:sub"
      values   = ["repo:${var.github_repo}:environment:preview"]
    }
  }
}

resource "aws_iam_role" "github_preview" {
  provider           = aws.us_east
  count              = local.preview
  name               = "portfolio-github-preview"
  assume_role_policy = data.aws_iam_policy_document.github_preview_assume[0].json
}

# Limited to the preview function: this role can never touch production.
data "aws_iam_policy_document" "github_preview" {
  count = local.preview

  statement {
    sid = "PreviewFunction"
    actions = [
      "lambda:GetFunction",
      "lambda:GetFunctionConfiguration",
      "lambda:UpdateFunctionCode",
      "lambda:UpdateFunctionConfiguration",
      "lambda:PublishVersion",
      "lambda:ListVersionsByFunction",
      "lambda:GetAlias",
      "lambda:ListAliases",
      "lambda:CreateAlias",
      "lambda:UpdateAlias",
      "lambda:DeleteAlias",
      "lambda:GetFunctionUrlConfig",
      "lambda:ListFunctionUrlConfigs",
      "lambda:CreateFunctionUrlConfig",
      "lambda:DeleteFunctionUrlConfig",
      "lambda:GetPolicy",
      "lambda:AddPermission",
      "lambda:RemovePermission",
    ]
    resources = local.preview_arns
  }

  # Qualified ARNs only, so the workflow can prune old versions but not delete the function.
  statement {
    sid       = "PrunePreviewVersions"
    actions   = ["lambda:DeleteFunction"]
    resources = ["arn:aws:lambda:*:${local.account_id}:function:${local.preview_name}:*"]
  }
}

resource "aws_iam_role_policy" "github_preview" {
  provider = aws.us_east
  count    = local.preview
  name     = "preview"
  role     = aws_iam_role.github_preview[0].id
  policy   = data.aws_iam_policy_document.github_preview[0].json
}

output "github_preview_role_arn" {
  description = "Store as the AWS_PREVIEW_ROLE_ARN secret of the GitHub `preview` environment."
  value       = one(aws_iam_role.github_preview[*].arn)
}
