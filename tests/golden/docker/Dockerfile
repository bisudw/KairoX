# KairosDB 1.3.0 with its default H2 datastore, for recording golden cases.
# Built and run by tests/golden/record-in-docker.sh.
FROM eclipse-temurin:8-jre
ARG KAIROSDB_VERSION=1.3.0
ARG KAIROSDB_SHA256=
ADD https://github.com/kairosdb/kairosdb/releases/download/v${KAIROSDB_VERSION}/kairosdb-${KAIROSDB_VERSION}-1.tar.gz /tmp/kairosdb.tar.gz
RUN if [ -n "$KAIROSDB_SHA256" ]; then echo "$KAIROSDB_SHA256  /tmp/kairosdb.tar.gz" | sha256sum -c -; fi \
 && tar xzf /tmp/kairosdb.tar.gz -C /opt && rm /tmp/kairosdb.tar.gz \
 && sed -i 's/port: 8080/port: 18080/' /opt/kairosdb/conf/kairosdb.conf
EXPOSE 18080
CMD ["/opt/kairosdb/bin/kairosdb.sh", "run"]
