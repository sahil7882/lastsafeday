# The program in a container. It works on the folder that is mounted at /documents.
#
#   docker build -t lastsafeday .
#
# The page: open the address that it prints, and press Ctrl+C to stop.
#
#   docker run --rm -it --init -e TZ=Europe/Berlin -p 127.0.0.1:8080:8080 -v "$HOME/Documents/contracts:/documents" lastsafeday
#
# The terminal commands: add them at the end.
#
#   docker run --rm -it --init -e TZ=Europe/Berlin -v "$HOME/Documents/contracts:/documents" lastsafeday demo
#
# - TZ is your time zone. Without it, the program stops, because its "today" could be a day off.
# - On Linux, add --user "$(id -u):$(id -g)", so that it may write to your folder and the files are yours.
# - Keep the 127.0.0.1 in front of the port. Without it, other computers can reach the page, which has no login and no encryption.
# - For another port outside, such as 9000, use -p 127.0.0.1:9000:8080 and add at the end:
#   open . --no-browser --listen 0.0.0.0:8080 --host 127.0.0.1:9000
# - To read documents with Claude, add -e LASTSAFEDAY_ANTHROPIC_KEY. In the terminal, use: scan . --with claude
# - To read documents with a model on this computer, compose.yaml starts Ollama in a container, too. To use the Ollama that you
#   already have with Docker Desktop, add at the end:
#   open . --no-browser --listen 0.0.0.0:8080 --ollama host.docker.internal:11434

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
# The page starts there when it lists folders. It can't remember the chosen ones, so it doesn't try in your folder.
ENV HOME=/documents XDG_DATA_HOME=/nowhere
WORKDIR /documents
ENTRYPOINT ["/lastsafeday"]
EXPOSE 8080
CMD ["open", ".", "--no-browser", "--listen", "0.0.0.0:8080"]
