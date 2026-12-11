# GitHub Actions deploy access via OIDC: no long-lived AWS keys in GitHub. Created only when
# `github_repo` is set. The role's trust policy accepts only tokens for jobs that run in the
# repo's `production` environment, so required reviewers on that environment gate every deploy.
#
# The role can deploy the existing stack but cannot change IAM or create or delete a
# function, so changes to this file, to the Lambda role, or turning on `preview_enabled`
# are applied by the owner, not by CI.

variable "github_repo" {
  description = "Repository allowed to deploy, as `owner/name`. Empty creates nothing."
  type        = string
  default     = ""
}

variable "tf_state_bucket" {
  description = "S3 bucket holding the Terraform state; the deploy role may read and write it."
  type        = string
  default     = ""
}

locals {
  github_oidc = var.github_repo != "" ? 1 : 0
  account_id  = data.aws_caller_identity.current.account_id
}

data "aws_caller_identity" "current" {
  provider = aws.us_east
}

resource "aws_iam_openid_connect_provider" "github" {
  provider       = aws.us_east
  count          = local.github_oidc
  url            = "https://token.actions.githubusercontent.com"
  client_id_list = ["sts.amazonaws.com"]
}

data "aws_iam_policy_document" "github_assume" {
  count = local.github_oidc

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
      values   = ["repo:${var.github_repo}:environment:production"]
    }
  }
}

resource "aws_iam_role" "github_deploy" {
  provider           = aws.us_east
  count              = local.github_oidc
  name               = "portfolio-github-deploy"
  assume_role_policy = data.aws_iam_policy_document.github_assume[0].json
}

data "aws_iam_policy_document" "github_deploy" {
  count = local.github_oidc

  statement {
    sid = "LambdaDeploy"
    actions = [
      "lambda:Get*",
      "lambda:List*",
      "lambda:UpdateFunctionCode",
      "lambda:UpdateFunctionConfiguration",
      "lambda:PublishVersion",
      "lambda:CreateAlias",
      "lambda:UpdateAlias",
      "lambda:CreateFunctionUrlConfig",
      "lambda:UpdateFunctionUrlConfig",
      "lambda:AddPermission",
      "lambda:RemovePermission",
      "lambda:PutFunctionConcurrency",
      "lambda:TagResource",
      "lambda:UntagResource",
    ]
    # The preview function too, so CI can plan and update its settings (see preview.tf).
    resources = concat([
      "arn:aws:lambda:*:${local.account_id}:function:portfolio",
      "arn:aws:lambda:*:${local.account_id}:function:portfolio:*",
    ], var.preview_enabled ? local.preview_arns : [])
  }

  statement {
    sid       = "PassLambdaRole"
    actions   = ["iam:PassRole"]
    resources = [aws_iam_role.lambda_global.arn]

    condition {
      test     = "StringEquals"
      variable = "iam:PassedToService"
      values   = ["lambda.amazonaws.com"]
    }
  }

  # Read-only, so plan can refresh the IAM resources in this stack.
  statement {
    sid = "ReadStackIam"
    actions = [
      "iam:GetRole",
      "iam:GetRolePolicy",
      "iam:ListRolePolicies",
      "iam:ListAttachedRolePolicies",
      "iam:GetOpenIDConnectProvider",
    ]
    resources = concat([
      aws_iam_role.lambda_global.arn,
      aws_iam_role.github_deploy[0].arn,
      aws_iam_openid_connect_provider.github[0].arn,
    ], aws_iam_role.github_preview[*].arn)
  }

  statement {
    sid = "LogGroup"
    actions = [
      "logs:CreateLogGroup",
      "logs:PutRetentionPolicy",
      "logs:ListTagsForResource",
      "logs:ListTagsLogGroup",
      "logs:TagResource",
    ]
    resources = concat([
      "arn:aws:logs:*:${local.account_id}:log-group:/aws/lambda/portfolio",
      "arn:aws:logs:*:${local.account_id}:log-group:/aws/lambda/portfolio:*",
      ], var.preview_enabled ? [
      "arn:aws:logs:*:${local.account_id}:log-group:/aws/lambda/${local.preview_name}",
      "arn:aws:logs:*:${local.account_id}:log-group:/aws/lambda/${local.preview_name}:*",
    ] : [])
  }

  statement {
    sid = "Alarms"
    actions = [
      "cloudwatch:PutMetricAlarm",
      "cloudwatch:ListTagsForResource",
      "cloudwatch:TagResource",
    ]
    resources = ["arn:aws:cloudwatch:*:${local.account_id}:alarm:portfolio-*"]
  }

  # These Describe calls do not support resource-level scoping.
  statement {
    sid       = "Describe"
    actions   = ["logs:DescribeLogGroups", "cloudwatch:DescribeAlarms"]
    resources = ["*"]
  }

  statement {
    sid = "AlarmTopic"
    actions = [
      "sns:CreateTopic",
      "sns:GetTopicAttributes",
      "sns:SetTopicAttributes",
      "sns:ListTagsForResource",
      "sns:TagResource",
      "sns:Subscribe",
      "sns:ListSubscriptionsByTopic",
      "sns:GetSubscriptionAttributes",
      "sns:SetSubscriptionAttributes",
    ]
    resources = [
      "arn:aws:sns:*:${local.account_id}:portfolio-alarms",
      "arn:aws:sns:*:${local.account_id}:portfolio-alarms:*",
    ]
  }

  statement {
    sid       = "StateBucket"
    actions   = ["s3:ListBucket"]
    resources = ["arn:aws:s3:::${var.tf_state_bucket}"]
  }

  # Objects include the `.tflock` lock file, which is created and deleted on every run.
  statement {
    sid       = "StateObjects"
    actions   = ["s3:GetObject", "s3:PutObject", "s3:DeleteObject"]
    resources = ["arn:aws:s3:::${var.tf_state_bucket}/*"]
  }
}

resource "aws_iam_role_policy" "github_deploy" {
  provider = aws.us_east
  count    = local.github_oidc
  name     = "deploy"
  role     = aws_iam_role.github_deploy[0].id
  policy   = data.aws_iam_policy_document.github_deploy[0].json

  lifecycle {
    precondition {
      condition     = var.tf_state_bucket != ""
      error_message = "tf_state_bucket must be set when github_repo is set."
    }
  }
}

output "github_deploy_role_arn" {
  description = "Store as the AWS_DEPLOY_ROLE_ARN secret of the GitHub `production` environment."
  value       = one(aws_iam_role.github_deploy[*].arn)
}
