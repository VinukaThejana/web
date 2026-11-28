# The four per-region copies moved into `modules/region`. These blocks re-address the
# existing state so the functions and URLs are updated in place, not destroyed and recreated.
# They can be deleted once every state that predates the module has been applied.

moved {
  from = aws_lambda_function.portfolio_ap
  to   = module.ap_southeast_1.aws_lambda_function.this
}

moved {
  from = aws_lambda_function_url.portfolio_ap
  to   = module.ap_southeast_1.aws_lambda_function_url.unqualified
}

