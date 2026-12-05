# Delivery outcomes

- [ ] Publish the Canvas Board app as a persistent managed website.
  - The hosted site serves the existing infinite canvas UI at `/`.
  - The hosted container builds from the committed source and starts on the platform-provided `PORT`.
  - The application exposes an unauthenticated successful health response at `/api/health`.
- [ ] Preserve Canvas Board functionality in the hosted build.
  - The app retains pan, zoom, fit-to-view, tabs, search, media viewing, saved state, and 3D gallery modes.
  - Media scanning uses the deployment's `/app/media` directory through `MEDIA_ROOT`; container filesystems are ephemeral, so durable user media is not implied by this publication.
