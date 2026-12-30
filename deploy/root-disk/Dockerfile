# For hosts that give the disk to root and offer no way to change that (docs/self-hosting.md).
# Hands /data to the album's own user, then runs the album as that user, not as root.
ARG ALBUM_IMAGE=ghcr.io/alexandre-k/omohide-poroporo:latest
FROM ${ALBUM_IMAGE}
USER root
CMD ["sh", "-c", "chown 10001:10001 /data && exec setpriv --reuid=10001 --regid=10001 --clear-groups --no-new-privs /usr/local/bin/omohide-server"]
