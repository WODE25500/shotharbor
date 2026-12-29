# Security Policy

## Supported versions

Security fixes are applied to the latest published `0.1.x` release.

## Reporting a vulnerability

Use GitHub private vulnerability reporting. Do not publish exploit details,
private media paths, extracted frames, model caches, or catalog databases.

## Security and privacy model

- ShotHarbor does not upload source media.
- Model weights are downloaded from a user-selected Hugging Face model ID on
  first use unless a local model directory is supplied.
- The SQLite catalog and extracted frames contain local paths and media
  content. Treat them as private user data.
- FFmpeg and FFprobe are invoked with argument lists and never through a shell.
- Model IDs and paths are validated before filesystem or network use.
- Frame extraction writes only below the configured ShotHarbor frame cache.

