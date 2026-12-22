-- OpenDesk Terminal — esquema od_* v1.1 (migracion aditiva sobre history.db).
-- Incrustado en la app (history.rs, include_str!): se aplica en una
-- transaccion al arrancar si od_schema_meta no esta en 1.1, con copia
-- previa automatica (VACUUM INTO) si la base ya existia. Solo crea
-- tablas/vistas od_* y rellena el catalogo od_series/od_event desde lo
-- legacy; nunca altera ni borra las tablas legacy. Idempotente.
-- Diseno y verificacion: pieza OD-BD contraste history.db (2026-12-22).

-- ---------------------------------------------------------------------------
-- LEGACY history.db tal como lo crea History::open_at (main hasta PR #14).
-- Solo CREATE IF NOT EXISTS: sobre la base real no cambia nada; sobre un fichero
-- vacio deja la estructura legacy exacta (category/note al final, como quedan
-- tras el ALTER de la migracion legacy). La migracion od_* NO altera estas tablas.
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS series (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    source TEXT NOT NULL,
    licence TEXT NOT NULL,
    frequency TEXT NOT NULL,
    units TEXT NOT NULL,
    adjusted INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL DEFAULT 0,
    category TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS observations (
    series_id TEXT NOT NULL REFERENCES series(id),
    date TEXT NOT NULL,
    value REAL NOT NULL,
    published TEXT,
    fetched_at INTEGER NOT NULL,
    PRIMARY KEY (series_id, date, published)
);
CREATE TABLE IF NOT EXISTS events (
    id INTEGER PRIMARY KEY,
    date TEXT NOT NULL,
    title TEXT NOT NULL,
    kind TEXT NOT NULL,
    source TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS sync_log (
    source TEXT PRIMARY KEY,
    last_try_ms INTEGER NOT NULL DEFAULT 0,
    last_ok_ms INTEGER NOT NULL DEFAULT 0,
    last_error TEXT
);
CREATE TABLE IF NOT EXISTS releases (
    date TEXT NOT NULL,
    name TEXT NOT NULL,
    source TEXT NOT NULL,
    PRIMARY KEY (date, name, source)
);
CREATE INDEX IF NOT EXISTS observations_series_date
    ON observations (series_id, date);


-- ---------------------------------------------------------------------------
-- Metadatos del esquema
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS od_schema_meta (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL CHECK (updated_at GLOB '????-??-??T??:??:??Z')
);

INSERT INTO od_schema_meta (key, value, updated_at) VALUES
    ('schema_name',    'opendesk-esquema-base-datos', '2026-12-22T00:00:00Z'),
    ('schema_version', '1.1',                         '2026-12-22T00:00:00Z'),
    ('legacy_history_schema', 'series/observations/events/sync_log/releases (main hasta PR #14)', '2026-12-22T00:00:00Z'),
    ('timestamp_convention', 'od_*: TEXT ISO-8601 UTC segundos con Z; legacy: fechas YYYY-MM-DD y epoch ms INTEGER', '2026-12-22T00:00:00Z')
ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at;

-- ---------------------------------------------------------------------------
-- Fuentes, versiones de términos y datasets
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS od_source (
    id             INTEGER PRIMARY KEY,
    code           TEXT NOT NULL UNIQUE,               -- p. ej. 'coinbase_exchange'
    name           TEXT NOT NULL,
    provider       TEXT,
    source_kind    TEXT NOT NULL CHECK (source_kind IN
                     ('official','exchange','api_free_key','scraping_fragile',
                      'manual','paid_not_viable','internal_derived','other')),
    homepage_url   TEXT,
    access_kind    TEXT CHECK (access_kind IN
                     ('public_no_key','api_key_personal','download','manual','none')),
    requires_key   INTEGER NOT NULL DEFAULT 0 CHECK (requires_key IN (0,1)),
    -- La clave NUNCA se guarda aquí: solo en el llavero de Windows del PC de Daniel.
    cost_class     TEXT NOT NULL DEFAULT 'free' CHECK (cost_class IN ('free','paid','unknown')),
    status         TEXT NOT NULL DEFAULT 'candidate' CHECK (status IN
                     ('candidate','verified','active','disabled','broken','retired')),
    plan_b         TEXT,
    app_catalog_code TEXT UNIQUE,                     -- id en sources.rs de la app ('fred','ecb','coinbase'...)
    legacy_sync_code TEXT UNIQUE,                     -- clave en sync_log legacy ('fred','ecb','eurostat')
    notes          TEXT,
    created_at     TEXT NOT NULL CHECK (created_at GLOB '????-??-??T??:??:??Z'),
    updated_at     TEXT NOT NULL CHECK (updated_at GLOB '????-??-??T??:??:??Z')
);

-- Cada comprobación de términos es una fila nueva: nunca se sobrescribe la anterior.
CREATE TABLE IF NOT EXISTS od_source_terms (
    id                    INTEGER PRIMARY KEY,
    source_id             INTEGER NOT NULL REFERENCES od_source(id),
    version_label         TEXT,                        -- p. ej. 'EEA v2.0 2025-07-21'
    terms_url             TEXT NOT NULL,
    effective_at          TEXT CHECK (effective_at IS NULL OR effective_at GLOB '????-??-??T??:??:??Z'),
    checked_at            TEXT NOT NULL CHECK (checked_at GLOB '????-??-??T??:??:??Z'),
    licence_class         TEXT NOT NULL CHECK (licence_class IN
                            ('open_official','personal_research','personal_only',
                             'personal_noncommercial','grey_area_local_only',
                             'non_display','no_persistent_storage','unknown')),
    personal_only         INTEGER NOT NULL DEFAULT 1 CHECK (personal_only IN (0,1)),
    store_allowed         INTEGER CHECK (store_allowed IN (0,1)),        -- NULL = no expreso
    display_allowed       INTEGER CHECK (display_allowed IN (0,1)),
    derived_allowed       INTEGER CHECK (derived_allowed IN (0,1)),      -- derivados internos
    export_allowed        INTEGER NOT NULL DEFAULT 0 CHECK (export_allowed IN (0,1)),
    redistribute_allowed  INTEGER NOT NULL DEFAULT 0 CHECK (redistribute_allowed IN (0,1)),
    benchmark_allowed     INTEGER CHECK (benchmark_allowed IN (0,1)),    -- crear índices propios
    ai_training_allowed   INTEGER CHECK (ai_training_allowed IN (0,1)),
    attribution_text      TEXT,
    retention_note        TEXT,                        -- p. ej. 'no_plazo_expreso'
    notes                 TEXT,
    UNIQUE (source_id, terms_url, checked_at)
);

CREATE TABLE IF NOT EXISTS od_dataset (
    id              INTEGER PRIMARY KEY,
    source_id       INTEGER NOT NULL REFERENCES od_source(id),
    code            TEXT NOT NULL,
    name            TEXT NOT NULL,
    description     TEXT,
    coverage_start  TEXT CHECK (coverage_start IS NULL OR coverage_start GLOB '????-??-??T??:??:??Z'),
    coverage_end    TEXT CHECK (coverage_end   IS NULL OR coverage_end   GLOB '????-??-??T??:??:??Z'),
    geography       TEXT,
    delay_seconds   INTEGER CHECK (delay_seconds IS NULL OR delay_seconds >= 0),
    rate_limit_note TEXT,
    status          TEXT NOT NULL DEFAULT 'candidate' CHECK (status IN
                      ('candidate','verified','active','disabled','broken','retired')),
    UNIQUE (source_id, code)
);

-- ---------------------------------------------------------------------------
-- Identidad: od_subject es el registro común de "cosas" seguibles.
-- Cada entidad/instrumento/listing/venue/zona/cohorte tiene su fila subject
-- y su tabla de detalle con subject_id como clave primaria.
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS od_subject (
    id           INTEGER PRIMARY KEY,
    subject_type TEXT NOT NULL CHECK (subject_type IN
                   ('entity','instrument','listing','venue','geo_area','cohort','other')),
    code         TEXT NOT NULL,                        -- código interno estable
    display_name TEXT NOT NULL,
    status       TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','inactive','merged')),
    created_at   TEXT NOT NULL CHECK (created_at GLOB '????-??-??T??:??:??Z'),
    updated_at   TEXT NOT NULL CHECK (updated_at GLOB '????-??-??T??:??:??Z'),
    UNIQUE (subject_type, code)
);

CREATE TABLE IF NOT EXISTS od_entity (
    subject_id   INTEGER PRIMARY KEY REFERENCES od_subject(id),
    entity_kind  TEXT NOT NULL CHECK (entity_kind IN
                   ('company','state','central_bank','fund','protocol','person_legal',
                    'issuer','investor','other')),
    country_code TEXT,                                 -- ISO 3166-1 alfa-2 si aplica
    sector       TEXT,
    notes        TEXT
);

CREATE TABLE IF NOT EXISTS od_instrument (
    subject_id        INTEGER PRIMARY KEY REFERENCES od_subject(id),
    instrument_kind   TEXT NOT NULL CHECK (instrument_kind IN
                        ('equity','etf','bond','future','option','perpetual','token',
                         'index','fx_pair','commodity','real_estate_property','vehicle',
                         'collectible','other')),
    issuer_subject_id INTEGER REFERENCES od_subject(id),
    currency          TEXT,                            -- ISO 4217 o código cripto
    expiry_at         TEXT CHECK (expiry_at IS NULL OR expiry_at GLOB '????-??-??T??:??:??Z'),
    strike            REAL,
    option_kind       TEXT CHECK (option_kind IN ('call','put')),
    multiplier        REAL,
    notes             TEXT
);

CREATE TABLE IF NOT EXISTS od_venue (
    subject_id  INTEGER PRIMARY KEY REFERENCES od_subject(id),
    venue_kind  TEXT NOT NULL CHECK (venue_kind IN
                  ('exchange','ats_dark_pool','otc','crypto_exchange','auction',
                   'listing_site','other')),
    country_code TEXT,
    timezone     TEXT,                                 -- zona del calendario del venue, p. ej. 'Europe/Madrid'
    notes        TEXT
);

CREATE TABLE IF NOT EXISTS od_listing (
    subject_id            INTEGER PRIMARY KEY REFERENCES od_subject(id),
    instrument_subject_id INTEGER NOT NULL REFERENCES od_subject(id),
    venue_subject_id      INTEGER NOT NULL REFERENCES od_subject(id),
    symbol                TEXT NOT NULL,               -- símbolo en ese venue; nunca identifica solo
    quote_currency        TEXT,
    tick_size             REAL,
    lot_size              REAL,
    is_primary            INTEGER NOT NULL DEFAULT 0 CHECK (is_primary IN (0,1)),
    valid_from            TEXT NOT NULL DEFAULT '1970-01-01T00:00:00Z' CHECK (valid_from GLOB '????-??-??T??:??:??Z'),
    valid_to              TEXT CHECK (valid_to   IS NULL OR valid_to   GLOB '????-??-??T??:??:??Z'),
    UNIQUE (venue_subject_id, symbol, valid_from)
);

CREATE TABLE IF NOT EXISTS od_geo_area (
    subject_id        INTEGER PRIMARY KEY REFERENCES od_subject(id),
    level             TEXT NOT NULL CHECK (level IN
                        ('country','region','province','city','district','zone','global')),
    country_code      TEXT,
    parent_subject_id INTEGER REFERENCES od_subject(id),
    latitude          REAL CHECK (latitude  IS NULL OR latitude  BETWEEN -90  AND 90),
    longitude         REAL CHECK (longitude IS NULL OR longitude BETWEEN -180 AND 180)
);

-- Cohorte = categoría/comparables con filtro versionado (inmobiliario, vehículos, sector...)
CREATE TABLE IF NOT EXISTS od_cohort_definition (
    subject_id     INTEGER PRIMARY KEY REFERENCES od_subject(id),
    version        INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    definition     TEXT NOT NULL,                      -- descripción legible del filtro
    filter_json    TEXT,                               -- filtro estructurado, si se formaliza
    valid_from     TEXT CHECK (valid_from IS NULL OR valid_from GLOB '????-??-??T??:??:??Z'),
    valid_to       TEXT CHECK (valid_to   IS NULL OR valid_to   GLOB '????-??-??T??:??:??Z')
);

CREATE TABLE IF NOT EXISTS od_cohort_member (
    cohort_subject_id INTEGER NOT NULL REFERENCES od_subject(id),
    subject_id        INTEGER NOT NULL REFERENCES od_subject(id),
    as_of             TEXT NOT NULL CHECK (as_of GLOB '????-??-??T??:??:??Z'),
    weight            REAL,
    PRIMARY KEY (cohort_subject_id, subject_id, as_of)
);

-- Identificadores externos: ISIN, LEI, CIK, FIGI, contrato cripto, etc.
CREATE TABLE IF NOT EXISTS od_identifier (
    id          INTEGER PRIMARY KEY,
    subject_id  INTEGER NOT NULL REFERENCES od_subject(id),
    scheme      TEXT NOT NULL,                         -- 'isin','lei','cik','figi','chain_contract','ticker_venue'...
    value       TEXT NOT NULL,
    chain       TEXT NOT NULL DEFAULT '',              -- para tokens: red; '' = no aplica (NULL romperia el UNIQUE)
    valid_from  TEXT CHECK (valid_from IS NULL OR valid_from GLOB '????-??-??T??:??:??Z'),
    valid_to    TEXT CHECK (valid_to   IS NULL OR valid_to   GLOB '????-??-??T??:??:??Z'),
    source_id   INTEGER REFERENCES od_source(id),
    UNIQUE (scheme, value, chain)
);

-- Relaciones: derivado->subyacente, ETF->componente, índice->componente,
-- token->red/protocolo, filial->matriz, inversor->ronda (vía evento), etc.
CREATE TABLE IF NOT EXISTS od_relationship (
    id              INTEGER PRIMARY KEY,
    from_subject_id INTEGER NOT NULL REFERENCES od_subject(id),
    to_subject_id   INTEGER NOT NULL REFERENCES od_subject(id),
    relationship    TEXT NOT NULL,                     -- 'underlying','index_component','subsidiary','token_of_protocol'...
    weight          REAL,
    valid_from      TEXT NOT NULL DEFAULT '1970-01-01T00:00:00Z' CHECK (valid_from GLOB '????-??-??T??:??:??Z'),
    valid_to        TEXT CHECK (valid_to   IS NULL OR valid_to   GLOB '????-??-??T??:??:??Z'),
    source_id       INTEGER REFERENCES od_source(id),
    notes           TEXT,
    CHECK (from_subject_id <> to_subject_id),
    UNIQUE (from_subject_id, to_subject_id, relationship, valid_from)
);

-- ---------------------------------------------------------------------------
-- Clasificación por ejes independientes (no un solo árbol)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS od_classification (
    id    INTEGER PRIMARY KEY,
    axis  TEXT NOT NULL,                               -- 'family','geography','transparency','layer','theme'...
    code  TEXT NOT NULL,
    label TEXT NOT NULL,
    UNIQUE (axis, code)
);

CREATE TABLE IF NOT EXISTS od_classification_assignment (
    subject_id        INTEGER NOT NULL REFERENCES od_subject(id),
    classification_id INTEGER NOT NULL REFERENCES od_classification(id),
    valid_from        TEXT NOT NULL DEFAULT '1970-01-01T00:00:00Z' CHECK (valid_from GLOB '????-??-??T??:??:??Z'),
    valid_to          TEXT CHECK (valid_to   IS NULL OR valid_to   GLOB '????-??-??T??:??:??Z'),
    PRIMARY KEY (subject_id, classification_id, valid_from)
);

-- ---------------------------------------------------------------------------
-- Métricas, retención y series
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS od_metric (
    id           INTEGER PRIMARY KEY,
    code         TEXT NOT NULL UNIQUE,                 -- 'close','yield','cpi_yoy','funding_rate','price_per_m2','tvl'...
    name         TEXT NOT NULL,
    default_unit TEXT,
    description  TEXT
);

CREATE TABLE IF NOT EXISTS od_retention_policy (
    id            INTEGER PRIMARY KEY,
    code          TEXT NOT NULL UNIQUE,                -- 'crypto_15m_long','daily_long','snapshot_long','cache_temporary'...
    description   TEXT NOT NULL,
    keep_days     INTEGER CHECK (keep_days IS NULL OR keep_days > 0),  -- NULL = a largo plazo
    notes         TEXT
);

-- Una serie = un sujeto + una métrica + una fuente (o una derivada interna).
-- La licencia vive aquí (por serie), heredada de los términos de la fuente
-- y endurecida si hace falta; nunca se relaja sin nueva fila de términos.
CREATE TABLE IF NOT EXISTS od_series (
    id                  INTEGER PRIMARY KEY,
    code                TEXT NOT NULL UNIQUE,          -- código interno estable
    name                TEXT NOT NULL,
    subject_id          INTEGER REFERENCES od_subject(id),
    metric_id           INTEGER NOT NULL REFERENCES od_metric(id),
    dataset_id          INTEGER REFERENCES od_dataset(id),
    source_id           INTEGER REFERENCES od_source(id),
    terms_id            INTEGER REFERENCES od_source_terms(id),
    external_code       TEXT,                          -- id/símbolo en la fuente
    is_derived          INTEGER NOT NULL DEFAULT 0 CHECK (is_derived IN (0,1)),
    frequency_code      TEXT NOT NULL CHECK (frequency_code IN
                          ('tick','15m','1h','4h','daily','weekly','2weekly','monthly',
                           'quarterly','annual','event','snapshot','irregular')),
    timeframe_seconds   INTEGER CHECK (timeframe_seconds IS NULL OR timeframe_seconds > 0),
    calendar_timezone   TEXT NOT NULL DEFAULT 'UTC',   -- para diario/semanal de mercados con sesión
    unit                TEXT,
    currency            TEXT,
    delay_seconds       INTEGER CHECK (delay_seconds IS NULL OR delay_seconds >= 0),
    coverage_start      TEXT CHECK (coverage_start IS NULL OR coverage_start GLOB '????-??-??T??:??:??Z'),
    coverage_end        TEXT CHECK (coverage_end   IS NULL OR coverage_end   GLOB '????-??-??T??:??:??Z'),
    adjustment_default  TEXT NOT NULL DEFAULT 'none' CHECK (adjustment_default IN
                          ('none','split_div_adjusted','seasonally_adjusted','other')),
    licence_class       TEXT NOT NULL DEFAULT 'unknown' CHECK (licence_class IN
                          ('open_official','personal_research','personal_only',
                           'personal_noncommercial','grey_area_local_only',
                           'non_display','no_persistent_storage','unknown')),
    personal_only       INTEGER NOT NULL DEFAULT 1 CHECK (personal_only IN (0,1)),
    store_allowed       INTEGER CHECK (store_allowed IN (0,1)),
    display_allowed     INTEGER CHECK (display_allowed IN (0,1)),
    derived_allowed     INTEGER CHECK (derived_allowed IN (0,1)),
    export_allowed      INTEGER NOT NULL DEFAULT 0 CHECK (export_allowed IN (0,1)),
    redistribute_allowed INTEGER NOT NULL DEFAULT 0 CHECK (redistribute_allowed IN (0,1)),
    attribution_text    TEXT,
    retention_policy_id INTEGER REFERENCES od_retention_policy(id),
    status              TEXT NOT NULL DEFAULT 'candidate' CHECK (status IN
                          ('candidate','verified','active','disabled','broken','retired')),
    notes               TEXT,
    -- Puente con history.db legacy (PR #14): la serie legacy se conserva tal cual;
    -- estas columnas guardan su identidad y metadatos sin reinterpretarlos.
    legacy_series_id    TEXT UNIQUE,                   -- series.id ('DGS10', 'ECB:DFR', 'ESTAT:HICP_ES')
    legacy_source_text  TEXT,                          -- series.source = editor original (BLS, BCE...), NO el proveedor
    legacy_category     TEXT,                          -- series.category
    legacy_licence_text TEXT,                          -- series.licence (texto libre legacy)
    legacy_frequency_text TEXT,                        -- series.frequency ('daily','weekly','monthly','quarterly')
    legacy_adjusted     INTEGER CHECK (legacy_adjusted IN (0,1)),
    legacy_updated_at_ms INTEGER,                      -- series.updated_at (epoch ms; 0 = nunca)
    created_at          TEXT NOT NULL CHECK (created_at GLOB '????-??-??T??:??:??Z'),
    updated_at          TEXT NOT NULL CHECK (updated_at GLOB '????-??-??T??:??:??Z'),
    CHECK (is_derived = 1 OR source_id IS NOT NULL),
    CHECK (export_allowed = 0 OR store_allowed IS NOT 0)
);

CREATE UNIQUE INDEX IF NOT EXISTS od_series_source_external_uq
    ON od_series (source_id, external_code)
    WHERE external_code IS NOT NULL;

-- Series derivadas: fórmula, insumos y regla de calendario explícitos.
CREATE TABLE IF NOT EXISTS od_derived_definition (
    id               INTEGER PRIMARY KEY,
    output_series_id INTEGER NOT NULL UNIQUE REFERENCES od_series(id),
    formula          TEXT NOT NULL,                    -- p. ej. 'OHLCV 1h desde velas 15m: O=primera,H=max,L=min,C=ultima,V=suma'
    method           TEXT NOT NULL CHECK (method IN
                       ('resample_bars','ratio','spread','index_own','aggregate','other')),
    calendar_rule    TEXT,                             -- p. ej. 'UTC, semana ISO lun-dom; 2sem desde 2024-01-01'
    min_coverage     REAL CHECK (min_coverage IS NULL OR min_coverage BETWEEN 0 AND 1),
    version          INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    notes            TEXT
);

CREATE TABLE IF NOT EXISTS od_derived_input (
    derived_definition_id INTEGER NOT NULL REFERENCES od_derived_definition(id),
    input_series_id       INTEGER NOT NULL REFERENCES od_series(id),
    role                  TEXT NOT NULL DEFAULT 'input',
    ordinal               INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (derived_definition_id, input_series_id, role)
);

-- ---------------------------------------------------------------------------
-- Ingesta: cada descarga queda registrada (procedencia y estado honesto)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS od_ingestion_run (
    id              INTEGER PRIMARY KEY,
    source_id       INTEGER REFERENCES od_source(id),
    dataset_id      INTEGER REFERENCES od_dataset(id),
    series_id       INTEGER REFERENCES od_series(id),
    adapter_name    TEXT NOT NULL,
    adapter_version TEXT,
    terms_id        INTEGER REFERENCES od_source_terms(id),  -- términos vigentes al descargar
    started_at      TEXT NOT NULL CHECK (started_at  GLOB '????-??-??T??:??:??Z'),
    finished_at     TEXT CHECK (finished_at IS NULL OR finished_at GLOB '????-??-??T??:??:??Z'),
    status          TEXT NOT NULL CHECK (status IN ('running','ok','partial','error')),
    range_start     TEXT CHECK (range_start IS NULL OR range_start GLOB '????-??-??T??:??:??Z'),
    range_end       TEXT CHECK (range_end   IS NULL OR range_end   GLOB '????-??-??T??:??:??Z'),
    rows_seen       INTEGER CHECK (rows_seen     IS NULL OR rows_seen     >= 0),
    rows_inserted   INTEGER CHECK (rows_inserted IS NULL OR rows_inserted >= 0),
    rows_updated    INTEGER CHECK (rows_updated  IS NULL OR rows_updated  >= 0),
    error_message   TEXT,
    CHECK (finished_at IS NULL OR finished_at >= started_at)
);

-- ---------------------------------------------------------------------------
-- Datos: observaciones (con vintages), velas, snapshots, eventos, documentos
-- ---------------------------------------------------------------------------
-- vintage_at = momento en que ESTA versión del dato se conoció.
-- Si la fuente no revisa, vintage_at = published_at o retrieved_at.
-- Nunca se sobrescribe una vintage anterior: se inserta una fila nueva.
CREATE TABLE IF NOT EXISTS od_observation (
    id               INTEGER PRIMARY KEY,
    series_id        INTEGER NOT NULL REFERENCES od_series(id),
    period_start     TEXT NOT NULL CHECK (period_start GLOB '????-??-??T??:??:??Z'),
    period_end       TEXT NOT NULL CHECK (period_end   GLOB '????-??-??T??:??:??Z'),
    observed_at      TEXT CHECK (observed_at  IS NULL OR observed_at  GLOB '????-??-??T??:??:??Z'),
    published_at     TEXT CHECK (published_at IS NULL OR published_at GLOB '????-??-??T??:??:??Z'),
    vintage_at       TEXT NOT NULL CHECK (vintage_at  GLOB '????-??-??T??:??:??Z'),
    retrieved_at     TEXT NOT NULL CHECK (retrieved_at GLOB '????-??-??T??:??:??Z'),
    value            REAL,
    value_text       TEXT,
    unit             TEXT,
    currency         TEXT,
    adjustment_code  TEXT NOT NULL DEFAULT 'none' CHECK (adjustment_code IN
                       ('none','split_div_adjusted','seasonally_adjusted','other')),
    quality          TEXT NOT NULL DEFAULT 'official' CHECK (quality IN
                       ('official','preliminary','revised','estimated','listing_ask',
                        'valuation','calculated','manual')),
    is_final         INTEGER NOT NULL DEFAULT 1 CHECK (is_final IN (0,1)),
    ingestion_run_id INTEGER REFERENCES od_ingestion_run(id),
    legacy_ref       TEXT,                             -- 'legacy-obs:<series_id>|<date>|<published o ->|<fetched_at>'
    legacy_fetched_at_ms INTEGER,                      -- observations.fetched_at (epoch ms) si viene del legacy
    CHECK (period_end > period_start),
    CHECK (value IS NOT NULL OR value_text IS NOT NULL),
    UNIQUE (series_id, period_start, period_end, vintage_at, adjustment_code)
);

-- Velas OHLCV. bar_start es el inicio del intervalo (UTC).
-- is_final=0: vela en curso, se reemplaza por upsert con el mismo bar_start.
-- is_final=1: vela cerrada; solo se corrige con registro en ingestion_run.
CREATE TABLE IF NOT EXISTS od_bar (
    id               INTEGER PRIMARY KEY,
    series_id        INTEGER NOT NULL REFERENCES od_series(id),
    timeframe_seconds INTEGER NOT NULL CHECK (timeframe_seconds > 0),
    bar_start        TEXT NOT NULL CHECK (bar_start GLOB '????-??-??T??:??:??Z'),
    bar_end          TEXT NOT NULL CHECK (bar_end   GLOB '????-??-??T??:??:??Z'),
    open             REAL NOT NULL,
    high             REAL NOT NULL,
    low              REAL NOT NULL,
    close            REAL NOT NULL,
    volume           REAL CHECK (volume IS NULL OR volume >= 0),
    quote_volume     REAL CHECK (quote_volume IS NULL OR quote_volume >= 0),  -- importe negociado en moneda cotizada
    source_time_ms   INTEGER,                          -- bar_start en epoch ms tal como lo da la fuente/cache
    legacy_ref       TEXT,                             -- p. ej. 'bars.db:BINANCE:BTCUSDT|15m|1766404800000'
    trades_count     INTEGER CHECK (trades_count IS NULL OR trades_count >= 0),
    is_final         INTEGER NOT NULL DEFAULT 1 CHECK (is_final IN (0,1)),
    quality          TEXT NOT NULL DEFAULT 'official' CHECK (quality IN
                       ('official','preliminary','revised','estimated','no_trades','calculated')),
    retrieved_at     TEXT NOT NULL CHECK (retrieved_at GLOB '????-??-??T??:??:??Z'),
    ingestion_run_id INTEGER REFERENCES od_ingestion_run(id),
    CHECK (bar_end > bar_start),
    CHECK (high >= low),
    CHECK (high >= open AND high >= close AND low <= open AND low <= close),
    UNIQUE (series_id, timeframe_seconds, bar_start)
);

-- Huecos conocidos: se registran, no se finge continuidad.
CREATE TABLE IF NOT EXISTS od_gap (
    id                INTEGER PRIMARY KEY,
    series_id         INTEGER NOT NULL REFERENCES od_series(id),
    timeframe_seconds INTEGER NOT NULL DEFAULT 0 CHECK (timeframe_seconds >= 0),  -- 0 = no aplica (NULL romperia el UNIQUE)
    gap_start         TEXT NOT NULL CHECK (gap_start GLOB '????-??-??T??:??:??Z'),
    gap_end           TEXT NOT NULL CHECK (gap_end   GLOB '????-??-??T??:??:??Z'),
    reason            TEXT NOT NULL CHECK (reason IN
                        ('pc_off_beyond_window','source_outage','source_no_data',
                         'not_yet_fetched','market_closed','unknown')),
    status            TEXT NOT NULL DEFAULT 'open' CHECK (status IN
                        ('open','backfilled','unrecoverable','not_a_gap')),
    detected_at       TEXT NOT NULL CHECK (detected_at GLOB '????-??-??T??:??:??Z'),
    resolved_at       TEXT CHECK (resolved_at IS NULL OR resolved_at GLOB '????-??-??T??:??:??Z'),
    notes             TEXT,
    CHECK (gap_end > gap_start),
    UNIQUE (series_id, timeframe_seconds, gap_start, gap_end)
);

-- Snapshots: foto fechada (anuncio, libro de órdenes, composición ETF, reservas...)
CREATE TABLE IF NOT EXISTS od_snapshot (
    id               INTEGER PRIMARY KEY,
    subject_id       INTEGER NOT NULL REFERENCES od_subject(id),
    series_id        INTEGER REFERENCES od_series(id),
    source_id        INTEGER REFERENCES od_source(id),
    snapshot_kind    TEXT NOT NULL,                    -- 'listing_ask','order_book','etf_holdings','reserves'...
    captured_at      TEXT NOT NULL CHECK (captured_at GLOB '????-??-??T??:??:??Z'),
    value            REAL,
    currency         TEXT,
    payload_json     TEXT,                             -- detalle estructurado si aplica
    quality          TEXT NOT NULL DEFAULT 'official' CHECK (quality IN
                       ('official','preliminary','estimated','listing_ask','valuation','manual')),
    dedupe_key       TEXT UNIQUE,
    ingestion_run_id INTEGER REFERENCES od_ingestion_run(id)
);

CREATE TABLE IF NOT EXISTS od_document (
    id               INTEGER PRIMARY KEY,
    source_id        INTEGER REFERENCES od_source(id),
    subject_id       INTEGER REFERENCES od_subject(id),
    document_kind    TEXT NOT NULL,                    -- 'filing','report','methodology','prospectus','note'...
    title            TEXT NOT NULL,
    published_at     TEXT CHECK (published_at IS NULL OR published_at GLOB '????-??-??T??:??:??Z'),
    retrieved_at     TEXT CHECK (retrieved_at IS NULL OR retrieved_at GLOB '????-??-??T??:??:??Z'),
    url              TEXT,
    local_path       TEXT,                             -- solo si la licencia permite guardar copia
    sha256           TEXT,
    licence_class    TEXT NOT NULL DEFAULT 'unknown',
    export_allowed   INTEGER NOT NULL DEFAULT 0 CHECK (export_allowed IN (0,1)),
    ingestion_run_id INTEGER REFERENCES od_ingestion_run(id)
);

CREATE UNIQUE INDEX IF NOT EXISTS od_document_sha256_uq
    ON od_document (sha256) WHERE sha256 IS NOT NULL;

CREATE TABLE IF NOT EXISTS od_event (
    id               INTEGER PRIMARY KEY,
    subject_id       INTEGER REFERENCES od_subject(id),   -- NULL = evento global/de calendario
    source_id        INTEGER REFERENCES od_source(id),
    document_id      INTEGER REFERENCES od_document(id),
    event_kind       TEXT NOT NULL,                    -- 'earnings','dividend','expiry','auction','release',
                                                       -- 'funding_round','split','index_change','unlock','price_cut'...
    title            TEXT NOT NULL,
    event_at         TEXT NOT NULL CHECK (event_at GLOB '????-??-??T??:??:??Z'),
    announced_at     TEXT CHECK (announced_at IS NULL OR announced_at GLOB '????-??-??T??:??:??Z'),
    value            REAL,
    currency         TEXT,
    payload_json     TEXT,                             -- p. ej. inversores/asignación/vesting de una ronda
    quality          TEXT NOT NULL DEFAULT 'official' CHECK (quality IN
                       ('official','preliminary','estimated','manual')),
    dedupe_key       TEXT UNIQUE,
    ingestion_run_id INTEGER REFERENCES od_ingestion_run(id),
    legacy_event_id  INTEGER UNIQUE,                   -- events.id legacy si viene de ahi
    legacy_source_text TEXT                            -- events.source legacy (texto libre)
);

-- ---------------------------------------------------------------------------
-- Seguimiento: watchlist, benchmark y caso concreto
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS od_watchlist (
    id         INTEGER PRIMARY KEY,
    code       TEXT NOT NULL UNIQUE,
    name       TEXT NOT NULL,
    created_at TEXT NOT NULL CHECK (created_at GLOB '????-??-??T??:??:??Z')
);

CREATE TABLE IF NOT EXISTS od_watch_item (
    id                  INTEGER PRIMARY KEY,
    watchlist_id        INTEGER NOT NULL REFERENCES od_watchlist(id),
    subject_id          INTEGER NOT NULL REFERENCES od_subject(id),
    benchmark_subject_id INTEGER REFERENCES od_subject(id),  -- índice/zona/modelo de referencia
    benchmark_series_id INTEGER REFERENCES od_series(id),
    cohort_subject_id   INTEGER REFERENCES od_subject(id),   -- comparables del caso concreto
    priority            INTEGER NOT NULL DEFAULT 0,
    active              INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0,1)),
    note                TEXT,
    added_at            TEXT NOT NULL CHECK (added_at GLOB '????-??-??T??:??:??Z'),
    UNIQUE (watchlist_id, subject_id)
);

CREATE TABLE IF NOT EXISTS od_benchmark_link (
    id                   INTEGER PRIMARY KEY,
    subject_id           INTEGER NOT NULL REFERENCES od_subject(id),
    benchmark_subject_id INTEGER REFERENCES od_subject(id),
    benchmark_series_id  INTEGER REFERENCES od_series(id),
    relation             TEXT NOT NULL DEFAULT 'benchmark',  -- 'benchmark','cohort_median','zone_index'...
    valid_from           TEXT NOT NULL DEFAULT '1970-01-01T00:00:00Z' CHECK (valid_from GLOB '????-??-??T??:??:??Z'),
    valid_to             TEXT CHECK (valid_to   IS NULL OR valid_to   GLOB '????-??-??T??:??:??Z'),
    CHECK (benchmark_subject_id IS NOT NULL OR benchmark_series_id IS NOT NULL),
    UNIQUE (subject_id, benchmark_subject_id, benchmark_series_id, relation, valid_from)
);

-- ---------------------------------------------------------------------------
-- Índices de consulta
-- ---------------------------------------------------------------------------
CREATE INDEX IF NOT EXISTS od_bar_series_time_idx
    ON od_bar (series_id, timeframe_seconds, bar_start DESC);
CREATE INDEX IF NOT EXISTS od_observation_series_period_idx
    ON od_observation (series_id, period_start DESC, vintage_at DESC);
CREATE INDEX IF NOT EXISTS od_event_subject_time_idx
    ON od_event (subject_id, event_at DESC);
CREATE INDEX IF NOT EXISTS od_event_time_idx
    ON od_event (event_at DESC);
CREATE INDEX IF NOT EXISTS od_gap_series_status_idx
    ON od_gap (series_id, status, gap_start);
CREATE INDEX IF NOT EXISTS od_ingestion_source_started_idx
    ON od_ingestion_run (source_id, started_at DESC);
CREATE INDEX IF NOT EXISTS od_identifier_scheme_value_idx
    ON od_identifier (scheme, value);
CREATE INDEX IF NOT EXISTS od_relationship_from_idx
    ON od_relationship (from_subject_id, relationship);
CREATE INDEX IF NOT EXISTS od_relationship_to_idx
    ON od_relationship (to_subject_id, relationship);
CREATE INDEX IF NOT EXISTS od_snapshot_subject_time_idx
    ON od_snapshot (subject_id, snapshot_kind, captured_at DESC);
CREATE UNIQUE INDEX IF NOT EXISTS od_observation_legacy_ref_uq
    ON od_observation (legacy_ref) WHERE legacy_ref IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS od_bar_legacy_ref_uq
    ON od_bar (legacy_ref) WHERE legacy_ref IS NOT NULL;
CREATE INDEX IF NOT EXISTS od_series_legacy_idx
    ON od_series (legacy_series_id) WHERE legacy_series_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS od_watch_item_active_idx
    ON od_watch_item (watchlist_id, active, priority DESC);

-- ---------------------------------------------------------------------------
-- Vistas de procedencia y exportación
-- ---------------------------------------------------------------------------
CREATE VIEW IF NOT EXISTS od_v_series_provenance AS
SELECT s.id AS series_id, s.code AS series_code, s.name AS series_name,
       s.legacy_series_id, s.legacy_source_text, s.legacy_category,
       s.frequency_code, s.unit, s.currency, s.delay_seconds,
       s.licence_class, s.personal_only, s.export_allowed, s.redistribute_allowed,
       s.attribution_text, s.status AS series_status,
       src.code AS source_code, src.name AS source_name, src.app_catalog_code,
       t.terms_url, t.checked_at AS terms_checked_at, t.retention_note
FROM od_series s
LEFT JOIN od_source src ON src.id = s.source_id
LEFT JOIN od_source_terms t ON t.id = s.terms_id;

-- Solo estas series pueden salir en la exportación CSV.
CREATE VIEW IF NOT EXISTS od_v_exportable_series AS
SELECT * FROM od_v_series_provenance
WHERE export_allowed = 1 AND personal_only = 0;

-- ---------------------------------------------------------------------------
-- SEMILLA DE CATÁLOGO (EJEMPLO) — fuentes cripto verificadas el 2026-12-22.
-- Flags según opendesk-cripto-15min-terminos-v1.md. Sin series ni datos.
-- INSERT OR IGNORE: re-ejecutar el fichero no duplica ni sobrescribe.
-- ---------------------------------------------------------------------------
INSERT OR IGNORE INTO od_source
    (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
     cost_class, status, plan_b, app_catalog_code, notes, created_at, updated_at)
VALUES
    ('coinbase_exchange', 'Coinbase Exchange', 'Coinbase', 'exchange',
     'https://docs.cdp.coinbase.com', 'public_no_key', 0, 'free', 'verified',
     'Kraken como contraste', 'coinbase', 'Spot principal recomendado; velas 15m, máx. 300 por petición.',
     '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z'),
    ('kraken_eea', 'Kraken (EEA)', 'Kraken', 'exchange',
     'https://docs.kraken.com', 'public_no_key', 0, 'free', 'verified',
     'Coinbase como principal', 'kraken', 'Contraste y pares EUR; OHLC solo últimas 720 velas (7,5 días en 15m).',
     '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z'),
    ('deribit', 'Deribit', 'Deribit FZE', 'exchange',
     'https://docs.deribit.com', 'public_no_key', 0, 'free', 'verified',
     NULL, 'deribit', 'Opciones y perpetuos; funding, IV, griegas vía ticker.',
     '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z'),
    ('defillama', 'DefiLlama', 'DefiLlama', 'api_free_key',
     'https://defillama.com', 'public_no_key', 0, 'free', 'verified',
     NULL, NULL, 'TVL/DeFi; capa lenta, diario/semanal basta.',
     '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z');

INSERT OR IGNORE INTO od_source_terms
    (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
     personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
     redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
     retention_note, notes)
SELECT id, 'Market Data Terms (actualizados 2026-08-07)',
       'https://www.coinbase.com/legal/market_data', '2026-08-07T00:00:00Z',
       '2026-12-22T00:00:00Z', 'personal_research',
       1, NULL, 1, 1, 0, 0, 0, 0, 'Coinbase Exchange',
       'no_plazo_expreso',
       'Licencia personal/investigación expresa. Prohibido redistribuir, crear benchmarks y entrenar IA.'
FROM od_source WHERE code = 'coinbase_exchange';

INSERT OR IGNORE INTO od_source_terms
    (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
     personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
     redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
     retention_note, notes)
SELECT id, 'EEA Terms v2.0 (2025-07-21)',
       'https://eu.kraken.com/legal/eea-terms', '2025-07-21T00:00:00Z',
       '2026-12-22T00:00:00Z', 'personal_only',
       1, NULL, 1, 1, 0, 0, NULL, NULL, 'Kraken',
       'no_plazo_expreso',
       'Uso solo para fines aprobados y en beneficio propio; licencia menos explícita que Coinbase.'
FROM od_source WHERE code = 'kraken_eea';

INSERT OR IGNORE INTO od_source_terms
    (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
     personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
     redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
     retention_note, notes)
SELECT id, 'Membership Terms, cláusula 2.10',
       'https://statics.deribit.com/files/CHANGES_DeribitExchangeMembershipTerms.pdf', NULL,
       '2026-12-22T00:00:00Z', 'personal_only',
       1, NULL, 1, 1, 0, 0, NULL, NULL, 'Deribit',
       'no_plazo_expreso',
       'Market data solo para uso personal; no agregar/revender/publicar sin aprobación escrita.'
FROM od_source WHERE code = 'deribit';

INSERT OR IGNORE INTO od_source_terms
    (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
     personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
     redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
     retention_note, notes)
SELECT id, 'Terms of Use (efectivos 2025-06-24)',
       'https://defillama.com/terms', '2025-06-24T00:00:00Z',
       '2026-12-22T00:00:00Z', 'personal_noncommercial',
       1, NULL, 1, 1, 0, 0, NULL, NULL, 'DefiLlama',
       'no_plazo_expreso',
       'Personal no comercial; no republicar ni revender. Guardar en local sin exportar.'
FROM od_source WHERE code = 'defillama';

-- ---------------------------------------------------------------------------
-- SEMILLA v1.1 — fuentes ya activas en history.db legacy (FRED, BCE, Eurostat),
-- metrica y retenciones base. Flags conservadores segun el codigo actual
-- (fred.rs / europe.rs): FRED personal y sin exportar (zona gris de archivo);
-- BCE/Eurostat reutilizacion libre citando la fuente. Sin claves: la de FRED
-- vive solo en el llavero de Windows.
-- ---------------------------------------------------------------------------
INSERT OR IGNORE INTO od_source
    (code, name, provider, source_kind, homepage_url, access_kind, requires_key,
     cost_class, status, plan_b, app_catalog_code, legacy_sync_code, notes,
     created_at, updated_at)
VALUES
    ('fred', 'FRED', 'Federal Reserve Bank of St. Louis', 'api_free_key',
     'https://fred.stlouisfed.org', 'api_key_personal', 1, 'free', 'active',
     NULL, 'fred', 'fred',
     '36 series de ciclo EE. UU. en history.db legacy; id legacy sin prefijo (DGS10), simbolo FRED:DGS10.',
     '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z'),
    ('ecb', 'ECB Data Portal', 'European Central Bank', 'official',
     'https://data-api.ecb.europa.eu', 'public_no_key', 0, 'free', 'active',
     NULL, 'ecb', 'ecb',
     '7 series BCE en history.db legacy; id legacy = simbolo (ECB:DFR).',
     '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z'),
    ('eurostat', 'Eurostat', 'European Commission', 'official',
     'https://ec.europa.eu/eurostat', 'public_no_key', 0, 'free', 'active',
     NULL, 'eurostat', 'eurostat',
     '6 series Eurostat en history.db legacy; id legacy = simbolo (ESTAT:HICP_ES).',
     '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z');

INSERT OR IGNORE INTO od_source_terms
    (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
     personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
     redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
     retention_note, notes)
SELECT id, 'Terminos API FRED (contraste 2026-12-22; URL oficial pendiente de reverificar)',
       'https://fred.stlouisfed.org', NULL, '2026-12-22T00:00:00Z',
       'grey_area_local_only', 1, NULL, 1, NULL, 0, 0, NULL, NULL,
       'This product uses the FRED API but is not endorsed or certified by the Federal Reserve Bank of St. Louis.',
       'solo_base_local_personal',
       'Zona gris de archivo: base local personal con atribucion y aviso, sin compartir datos ni exportaciones. 6 series del catalogo llevan ademas licencia restrictiva de su editor (ICE, Moody''s, S&P, Cboe, Freddie Mac, Michigan): ver legacy_licence_text por serie.'
FROM od_source WHERE code = 'fred';

INSERT OR IGNORE INTO od_source_terms
    (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
     personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
     redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
     retention_note, notes)
SELECT id, 'Reutilizacion libre citando la fuente (segun europe.rs)',
       'https://data-api.ecb.europa.eu', NULL, '2026-12-22T00:00:00Z',
       'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
       'Source: ECB statistics.', 'largo_plazo',
       'eSTR y tipos de referencia EUR: solo a titulo informativo, no precio negociable.'
FROM od_source WHERE code = 'ecb';

INSERT OR IGNORE INTO od_source_terms
    (source_id, version_label, terms_url, effective_at, checked_at, licence_class,
     personal_only, store_allowed, display_allowed, derived_allowed, export_allowed,
     redistribute_allowed, benchmark_allowed, ai_training_allowed, attribution_text,
     retention_note, notes)
SELECT id, 'Reutilizacion libre citando la fuente (segun europe.rs)',
       'https://ec.europa.eu/eurostat', NULL, '2026-12-22T00:00:00Z',
       'open_official', 0, 1, 1, 1, 1, 1, NULL, NULL,
       'Source: Eurostat (online data code in the series note).', 'largo_plazo',
       'El codigo de dataset va en la nota legacy de cada serie (prc_hicp_minr, namq_10_gdp, une_rt_m).'
FROM od_source WHERE code = 'eurostat';

INSERT OR IGNORE INTO od_metric (code, name, default_unit, description) VALUES
    ('observation_value', 'Valor de observacion macro/serie legacy', NULL,
     'Metrica generica para series legacy cuyo concepto fino aun no se modela; se refina por serie sin migrar datos.'),
    ('close', 'Precio de cierre', NULL, 'Cierre de vela OHLCV.');

INSERT OR IGNORE INTO od_retention_policy (code, description, keep_days, notes) VALUES
    ('macro_long', 'Observaciones macro con vintages, largo plazo', NULL, 'El vintage no se reconstruye despues: no purgar.'),
    ('crypto_15m_long', 'Velas cripto 15m nativas, largo plazo', NULL, NULL),
    ('daily_long', 'Diario acciones/indices/forex, largo plazo', NULL, NULL),
    ('cache_temporary', 'Intradia bajo demanda, caduca', 30, 'Solo series con esta politica se purgan.');

-- ---------------------------------------------------------------------------
-- VISTAS PUENTE con history.db legacy (solo lectura; no copian ni alteran nada).
-- Permiten consultar lo legacy con la semantica od_* antes de cualquier backfill.
-- OJO: observations.published NULL (Europa) hace que la PK legacy NO deduplique:
-- puede haber varias filas del mismo periodo. La vista _latest se queda con la
-- de mayor fetched_at; la vista _mapped las muestra todas, sin esconder el problema.
-- ---------------------------------------------------------------------------
CREATE VIEW IF NOT EXISTS od_v_legacy_series_map AS
SELECT ls.id AS legacy_series_id,
       CASE WHEN ls.id LIKE 'ECB:%' OR ls.id LIKE 'ESTAT:%' THEN ls.id
            ELSE 'FRED:' || ls.id END AS canonical_code,
       CASE WHEN ls.id LIKE 'ECB:%' THEN 'ecb'
            WHEN ls.id LIKE 'ESTAT:%' THEN 'eurostat'
            ELSE 'fred' END AS inferred_source_code,
       ls.name, ls.source AS legacy_source_text, ls.category, ls.licence,
       ls.frequency, ls.units, ls.adjusted, ls.updated_at AS legacy_updated_at_ms,
       os.id AS od_series_id, os.code AS od_series_code, os.status AS od_series_status
FROM series ls
LEFT JOIN od_series os ON os.legacy_series_id = ls.id;

CREATE VIEW IF NOT EXISTS od_v_legacy_observations_mapped AS
SELECT o.series_id AS legacy_series_id,
       os.id AS od_series_id, os.code AS od_series_code,
       o.date AS period_date,
       o.date || 'T00:00:00Z' AS period_start,
       CASE ls.frequency
           WHEN 'daily'     THEN date(o.date, '+1 day')
           WHEN 'weekly'    THEN date(o.date, '+7 days')
           WHEN 'monthly'   THEN date(o.date, '+1 month')
           WHEN 'quarterly' THEN date(o.date, '+3 months')
           ELSE date(o.date, '+1 day') END || 'T00:00:00Z' AS period_end_nominal,
       o.value,
       o.published AS published_date,
       COALESCE(o.published || 'T00:00:00Z',
                strftime('%Y-%m-%dT%H:%M:%SZ', o.fetched_at / 1000, 'unixepoch')) AS vintage_at,
       strftime('%Y-%m-%dT%H:%M:%SZ', o.fetched_at / 1000, 'unixepoch') AS retrieved_at,
       o.fetched_at AS legacy_fetched_at_ms,
       CASE WHEN o.published IS NULL THEN 'sin_vintage_fuente' ELSE 'vintage_fuente' END AS vintage_kind
FROM observations o
JOIN series ls ON ls.id = o.series_id
LEFT JOIN od_series os ON os.legacy_series_id = o.series_id;

CREATE VIEW IF NOT EXISTS od_v_legacy_observation_latest AS
SELECT * FROM (
    SELECT m.*,
           ROW_NUMBER() OVER (PARTITION BY m.legacy_series_id, m.period_date
                              ORDER BY m.legacy_fetched_at_ms DESC,
                                       COALESCE(m.published_date, '') DESC) AS rn
    FROM od_v_legacy_observations_mapped m
) WHERE rn = 1;

CREATE VIEW IF NOT EXISTS od_v_legacy_releases AS
SELECT date AS release_date, name, source AS legacy_source_code,
       'legacy-release:' || source || ':' || date || ':' || name AS dedupe_key
FROM releases;

CREATE VIEW IF NOT EXISTS od_v_legacy_sync_status AS
SELECT source AS legacy_sync_code, last_try_ms, last_ok_ms, last_error,
       CASE WHEN last_try_ms > 0 THEN strftime('%Y-%m-%dT%H:%M:%SZ', last_try_ms / 1000, 'unixepoch') END AS last_try_at,
       CASE WHEN last_ok_ms  > 0 THEN strftime('%Y-%m-%dT%H:%M:%SZ', last_ok_ms  / 1000, 'unixepoch') END AS last_ok_at
FROM sync_log;

-- ---------------------------------------------------------------------------
-- BACKFILL DE CATALOGO (solo catalogo; las observaciones NO se copian en esta
-- migracion: se consultan por las vistas puente y su backfill es pieza posterior).
-- Idempotente: INSERT OR IGNORE sobre legacy_series_id / legacy_event_id unicos.
-- No toca ninguna tabla legacy. Estado 'verified' provisional: el registro de
-- catalogo en codigo marcara active/retired en la pieza de integracion.
-- ---------------------------------------------------------------------------
INSERT OR IGNORE INTO od_series
    (code, name, subject_id, metric_id, dataset_id, source_id, terms_id,
     external_code, is_derived, frequency_code, timeframe_seconds,
     calendar_timezone, unit, currency, delay_seconds, adjustment_default,
     licence_class, personal_only, store_allowed, display_allowed,
     derived_allowed, export_allowed, redistribute_allowed, attribution_text,
     retention_policy_id, status, notes,
     legacy_series_id, legacy_source_text, legacy_category, legacy_licence_text,
     legacy_frequency_text, legacy_adjusted, legacy_updated_at_ms,
     created_at, updated_at)
SELECT
    CASE WHEN ls.id LIKE 'ECB:%' OR ls.id LIKE 'ESTAT:%' THEN ls.id
         ELSE 'FRED:' || ls.id END,
    ls.name, NULL,
    (SELECT id FROM od_metric WHERE code = 'observation_value'),
    NULL, src.id,
    (SELECT t.id FROM od_source_terms t WHERE t.source_id = src.id
      ORDER BY t.checked_at DESC, t.id DESC LIMIT 1),
    ls.id, 0,
    CASE WHEN ls.frequency IN ('daily','weekly','monthly','quarterly')
         THEN ls.frequency ELSE 'irregular' END,
    NULL, 'UTC', ls.units, NULL, NULL,
    CASE WHEN ls.adjusted = 1 THEN 'seasonally_adjusted' ELSE 'none' END,
    CASE WHEN src.code = 'fred' THEN 'grey_area_local_only' ELSE 'open_official' END,
    CASE WHEN src.code = 'fred' THEN 1 ELSE 0 END,
    CASE WHEN src.code = 'fred' THEN NULL ELSE 1 END,
    1, NULL,
    CASE WHEN src.code = 'fred' THEN 0 ELSE 1 END,
    CASE WHEN src.code = 'fred' THEN 0 ELSE 1 END,
    ls.licence,
    (SELECT id FROM od_retention_policy WHERE code = 'macro_long'),
    'verified', ls.note,
    ls.id, ls.source, ls.category, ls.licence, ls.frequency, ls.adjusted,
    ls.updated_at,
    CASE WHEN ls.updated_at > 0
         THEN strftime('%Y-%m-%dT%H:%M:%SZ', ls.updated_at / 1000, 'unixepoch')
         ELSE '2026-12-22T00:00:00Z' END,
    CASE WHEN ls.updated_at > 0
         THEN strftime('%Y-%m-%dT%H:%M:%SZ', ls.updated_at / 1000, 'unixepoch')
         ELSE '2026-12-22T00:00:00Z' END
FROM series ls
JOIN od_source src ON src.code =
    CASE WHEN ls.id LIKE 'ECB:%' THEN 'ecb'
         WHEN ls.id LIKE 'ESTAT:%' THEN 'eurostat'
         ELSE 'fred' END;

-- Eventos legacy (hoy la tabla existe pero el codigo no escribe ni lee en ella).
INSERT OR IGNORE INTO od_event
    (subject_id, source_id, document_id, event_kind, title, event_at,
     announced_at, value, currency, payload_json, quality, dedupe_key,
     ingestion_run_id, legacy_event_id, legacy_source_text)
SELECT NULL, NULL, NULL, e.kind, e.title, e.date || 'T00:00:00Z',
       NULL, NULL, NULL,
       CASE WHEN e.note <> '' THEN json_object('legacy_note', e.note) END,
       'manual', 'legacy-event:' || e.id, NULL, e.id, e.source
FROM events e;

