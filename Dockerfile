FROM node:22-bookworm-slim AS web
WORKDIR /web
COPY frontend/package*.json ./
RUN npm install --silent
COPY frontend ./
RUN npm run build
FROM rust:1-bookworm AS build
WORKDIR /app
COPY . .
RUN cargo build --release
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=build /app/target/release/validator-agent /app/validator-agent
COPY --from=web /web/dist /app/frontend/dist
COPY migrations /app/migrations
ENV APP_MODE=all
CMD ["/app/validator-agent"]
