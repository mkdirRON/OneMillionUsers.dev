FROM rust:1-trixie AS build
WORKDIR /plain
COPY Cargo.toml Cargo.lock ./
COPY src src
RUN cargo build --release --locked

FROM debian:trixie-slim
COPY --from=build /plain/target/release/plain /
CMD ["/plain"]
