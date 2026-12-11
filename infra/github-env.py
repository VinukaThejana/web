#!/usr/bin/env python3
"""Copies local deploy settings into a GitHub environment.

Run from anywhere, after `terraform apply` has created the role the
environment uses. Secret values go to `gh` on stdin and are never printed.

production (default): for every `TF_VAR_x: ${{ secrets.NAME }}` or
`${{ vars.NAME }}` line in .github/workflows/deploy.yml, reads `x` from
infra/terraform.tfvars and stores it as that secret or variable. Also stores
the Terraform state location and the deploy role ARN.

preview: for every `NAME_IN_WORKFLOW: ${{ secrets.NAME }}` line in
.github/workflows/preview.yml, reads the lower-cased name (without `APP_`)
from infra/preview.tfvars, e.g. `APP_RESEND_API_KEY` -> `resend_api_key`.
Also stores the preview role ARN.

    python3 infra/github-env.py [--env preview]            # show what would be set
    python3 infra/github-env.py [--env preview] --apply    # set it
"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INFRA = ROOT / "infra"

# Per environment: workflow, tfvars file, role output, and the secret that holds it.
ENVS = {
    "production": ("deploy.yml", "terraform.tfvars", "github_deploy_role_arn", "AWS_DEPLOY_ROLE_ARN"),
    "preview": ("preview.yml", "preview.tfvars", "github_preview_role_arn", "AWS_PREVIEW_ROLE_ARN"),
}


def tfvars(name: str) -> dict[str, str]:
    """Simple `key = "string"` / `key = number` lines of a tfvars file."""
    values = {}
    for line in (INFRA / name).read_text().splitlines():
        m = re.match(r'\s*([a-z_]+)\s*=\s*(".*"|[^#\s]+)\s*(#.*)?$', line)
        if m:
            raw = m.group(2)
            values[m.group(1)] = json.loads(raw) if raw.startswith('"') else raw
    return values


def mappings(env: str, workflow: str) -> list[tuple[str, str, str, bool]]:
    """(tfvars key, "secrets" or "vars", GitHub name, optional) from a workflow.

    A line with a `||` fallback is optional: a missing value is skipped, not reported.
    """
    text = (ROOT / ".github/workflows" / workflow).read_text()
    if env == "production":
        pattern = r"TF_VAR_([a-z_]+):\s*\$\{\{\s*(secrets|vars)\.([A-Z0-9_]+)(.*)"
        return [(k, kind, n, "||" in rest) for k, kind, n, rest in re.findall(pattern, text)]
    pattern = r"(?m)^\s*([A-Z][A-Z0-9_]*):\s*\$\{\{\s*(secrets|vars)\.([A-Z0-9_]+)(.*)"
    return [
        (name.removeprefix("APP_").lower(), kind, n, "||" in rest)
        for name, kind, n, rest in re.findall(pattern, text)
    ]


def backend() -> dict[str, str]:
    """The S3 backend settings `terraform init` was run with."""
    state = json.loads((INFRA / ".terraform/terraform.tfstate").read_text())
    return state["backend"]["config"]


def role_arn(output: str) -> str:
    out = subprocess.run(
        ["terraform", "output", "-raw", output],
        cwd=INFRA, capture_output=True, text=True,
    )
    return out.stdout.strip() if out.returncode == 0 else ""


def main() -> int:
    apply = "--apply" in sys.argv
    env = sys.argv[sys.argv.index("--env") + 1] if "--env" in sys.argv else "production"
    if env not in ENVS:
        print(f"unknown environment {env!r}; use one of {', '.join(ENVS)}")
        return 2
    workflow, tfvars_file, role_output, role_secret = ENVS[env]
    if not (INFRA / tfvars_file).exists():
        print(f"infra/{tfvars_file} not found")
        return 1

    values = tfvars(tfvars_file)
    plan: list[tuple[str, str, str]] = []  # (kind, name, value)
    missing = []

    for tf_name, kind, gh_name, optional in mappings(env, workflow):
        if tf_name == "github_repo":
            continue  # the workflow fills this from github.repository
        if str(values.get(tf_name, "")) != "":
            plan.append((kind, gh_name, str(values[tf_name])))
        elif not optional:
            missing.append(f"{gh_name} ({tfvars_file} has no {tf_name})")

    if env == "production":
        cfg = backend()
        for key, name in (("key", "TF_STATE_KEY"), ("region", "TF_STATE_REGION")):
            if cfg.get(key):
                plan.append(("vars", name, cfg[key]))
            else:
                missing.append(f"{name} (backend has no {key})")
        if not any(name == "TF_STATE_BUCKET" for _, name, _ in plan) and cfg.get("bucket"):
            plan.append(("vars", "TF_STATE_BUCKET", cfg["bucket"]))

    arn = role_arn(role_output)
    if arn:
        plan.append(("secrets", role_secret, arn))
    elif env == "production":
        missing.append(
            f"{role_secret}: no deploy role yet. Add github_repo = \"VinukaThejana/web\" "
            "to infra/terraform.tfvars, run `just deploy`, then run this again"
        )
    else:
        missing.append(
            f"{role_secret}: no preview role yet. Add preview_enabled = true "
            "to infra/terraform.tfvars, run `just deploy`, then run this again"
        )

    if apply:
        # Creates the environment only if it's missing: a PUT on an existing one could
        # replace its protection rules.
        path = f"repos/{{owner}}/{{repo}}/environments/{env}"
        exists = subprocess.run(["gh", "api", path], cwd=ROOT, capture_output=True).returncode == 0
        if not exists:
            subprocess.run(["gh", "api", "-X", "PUT", path], check=True, cwd=ROOT,
                           stdout=subprocess.DEVNULL)
            print(f"created GitHub environment {env}")

    for kind, name, value in plan:
        shown = "(hidden)" if kind == "secrets" else value
        print(f"{'set' if apply else 'would set'} {kind[:-1] if kind == 'secrets' else 'var'} {name} = {shown}")
        if not apply:
            continue
        if kind == "secrets":
            cmd = ["gh", "secret", "set", name, "--env", env]
            subprocess.run(cmd, input=value, text=True, check=True, cwd=ROOT,
                           stdout=subprocess.DEVNULL)
        else:
            cmd = ["gh", "variable", "set", name, "--env", env, "--body", value]
            subprocess.run(cmd, check=True, cwd=ROOT, stdout=subprocess.DEVNULL)

    for m in missing:
        print(f"missing: {m}")
    if not apply:
        print("\nNothing changed. Run with --apply to set these.")
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
