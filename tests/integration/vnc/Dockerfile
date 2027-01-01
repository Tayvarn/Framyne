# Real TigerVNC server used by Framyne's integration tests.
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      tigervnc-standalone-server tigervnc-tools xterm x11-xserver-utils fluxbox xauth procps \
    && rm -rf /var/lib/apt/lists/*
COPY entry.sh /entry.sh
RUN chmod +x /entry.sh
EXPOSE 5900
ENTRYPOINT ["/entry.sh"]
