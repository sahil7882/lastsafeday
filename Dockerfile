# The terminal program in a container. It works on the folder that is mounted at /documents:
#
#   docker build -t lastsafeday .
#   docker run --rm -it -e TZ=Europe/Berlin -v "$HOME/Documents/contracts:/documents" lastsafeday demo
#
# - TZ is your time zone. Without it, the program stops, because its "today" could be a day off.
# - On Linux, add --user "$(id -u):$(id -g)", so that it may write to your folder and the files are yours.
# - To read documents with Claude, add -e LASTSAFEDAY_ANTHROPIC_KEY and use: scan . --with claude
# - The page and Ollama don't work in the container yet.

FROM rust:1-alpine@sha256:8d4d01b8a90fa378730b35ca7a07c6dae02c95a3b4ca5e4905807206f26ae997 AS build
RUN apk add --no-cache musl-dev cmake make perl
WORKDIR /build
COPY . .
# The desktop app isn't built, but Cargo wants to see that it has a program.
RUN mkdir -p desktop/src desktop/tests && touch desktop/src/lib.rs desktop/src/main.rs desktop/tests/window.rs
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/build/target \
    cargo build --release --locked && cp target/release/lastsafeday /lastsafeday

# Has time zones and certificates, but no shell, and a user without rights.
FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5
COPY --from=build /lastsafeday /lastsafeday
# No place has this name. The program then asks for the real one instead of using UTC.
ENV TZ=Not/Set
WORKDIR /documents
ENTRYPOINT ["/lastsafeday"]
CMD ["--help"]
