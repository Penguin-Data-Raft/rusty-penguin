# Security Policy

## Supported Versions

| Version | Supported |
|---------|-----------|
| latest (main) | ✅ |

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues.**

To report a security vulnerability, please email:

**security@penguin-data-raft.io** _(or open a [GitHub Security Advisory](https://github.com/Penguin-Data-Raft/rusty-penguin/security/advisories/new))_

Please include:
- Description of the vulnerability
- Steps to reproduce
- Potential impact
- Any suggested mitigations

You can expect:
- **Acknowledgment** within 48 hours
- **Status update** within 7 days
- **Resolution** coordinated with you before public disclosure

We follow responsible disclosure — we will credit you in the release notes unless you prefer to remain anonymous.

## Security Best Practices

When deploying Rusty Penguin:

- **Rotate API keys regularly** — generate with `openssl rand -hex 32`
- **Never commit `.env` or config files with real credentials** — use the `.example` templates
- **Enable authentication in production** — `auth.enabled: true`
- **Use IAM roles** instead of static AWS credentials where possible
- **Restrict CORS origins** to your known clients
- **Use TLS** in front of the server (ALB, nginx, etc.)
- **Run as a non-root user** — the Docker image already does this
