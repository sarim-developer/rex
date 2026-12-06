# Build dist on a compatible Linux host before building this runtime-only image.
# From the application root: docker build -f /path/to/rex/deploy/Dockerfile -t my-rex-app .
FROM debian:bookworm-slim
WORKDIR /app
COPY --chown=10001:10001 dist/ /app/
ENV REX_HOST=0.0.0.0 PORT=3000
USER 10001:10001
EXPOSE 3000
STOPSIGNAL SIGTERM
ENTRYPOINT ["/app/server/application"]
