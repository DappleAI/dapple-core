# PostgreSQL with the pgvector and PostGIS extensions that the migrations need.
#
# Stay on the major version the docs name (18). A new major can't open an
# existing data directory without pg_upgrade, so Dependabot is told not to
# propose one (.github/dependabot.yml). The extension packages follow the
# image's own PG_MAJOR, so they always match the server.
FROM postgres:18
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
       "postgresql-${PG_MAJOR}-postgis-3" \
       "postgresql-${PG_MAJOR}-pgvector" \
    && rm -rf /var/lib/apt/lists/*
