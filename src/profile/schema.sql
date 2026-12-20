-- Empty libraries only. The legacy LibraryDB compatibility check compares
-- the complete schema, including its indexes and activity triggers.
CREATE TABLE files (
    path TEXT PRIMARY KEY,
    mtime REAL,
    size REAL,
    ext TEXT,
    resolution TEXT,
    title TEXT,
    series TEXT,
    series_group TEXT,
    volume TEXT,
    number TEXT,
    writer TEXT,
    creators TEXT,
    penciller TEXT,
    inker TEXT,
    colorist TEXT,
    letterer TEXT,
    cover_artist TEXT,
    editor TEXT,
    publisher TEXT,
    imprint TEXT,
    genre TEXT,
    volume_count TEXT,
    page_count TEXT,
    format TEXT,
    manga TEXT,
    language TEXT,
    rating TEXT,
    age_rating TEXT,
    publish_date TEXT,
    summary TEXT,
    characters TEXT,
    teams TEXT,
    locations TEXT,
    story_arc TEXT,
    tags TEXT,
    notes TEXT,
    web TEXT,
    isbn TEXT,
    book_type TEXT,
    thumb_path TEXT,
    cover_override_path TEXT,
    has_metadata INTEGER,
    metadata_override INTEGER,
    comicinfo_version INTEGER,
    album TEXT,
    album_artist TEXT,
    composer TEXT,
    duration_seconds REAL,
    bitrate REAL,
    sample_rate REAL,
    codec TEXT,
    container TEXT,
    channels REAL,
    track_number TEXT,
    track_total TEXT,
    disc_number TEXT,
    disc_total TEXT,
    mime_type TEXT,
    rating_override TEXT
);

CREATE TABLE dup_cache (
    a_path TEXT PRIMARY KEY,
    match_data TEXT
);

CREATE TABLE dup_target_index (
    full_path TEXT PRIMARY KEY,
    target_folder TEXT,
    name TEXT,
    size REAL,
    mtime REAL DEFAULT 0
);

CREATE TABLE library_scan_state (
    library_path TEXT PRIMARY KEY,
    status TEXT,
    fingerprint TEXT,
    root_mtime REAL DEFAULT 0,
    file_count INTEGER DEFAULT 0,
    indexed_count INTEGER DEFAULT 0,
    added_count INTEGER DEFAULT 0,
    updated_count INTEGER DEFAULT 0,
    removed_count INTEGER DEFAULT 0,
    last_scanned_at TEXT,
    last_checked_at TEXT,
    last_changed_at TEXT,
    last_error TEXT,
    scan_reason TEXT
);

CREATE TABLE library_folders (
    library_path TEXT,
    folder_path TEXT,
    parent_path TEXT,
    name TEXT,
    child_folder_count INTEGER DEFAULT 0,
    direct_file_count INTEGER DEFAULT 0,
    recursive_file_count INTEGER DEFAULT 0,
    last_seen_at TEXT,
    PRIMARY KEY (library_path, folder_path)
);

CREATE TABLE library_meta (
    key TEXT PRIMARY KEY,
    value TEXT
);

CREATE TABLE text_metadata (
    content_hash TEXT PRIMARY KEY,
    metadata_json TEXT NOT NULL,
    record_json TEXT NOT NULL,
    cover_path TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL
);

CREATE TABLE text_metadata_paths (
    path TEXT PRIMARY KEY,
    content_hash TEXT NOT NULL,
    FOREIGN KEY (content_hash) REFERENCES text_metadata(content_hash)
);

CREATE TABLE reading_states (
    item_id TEXT PRIMARY KEY,
    file_path TEXT NOT NULL UNIQUE,
    format TEXT NOT NULL DEFAULT '',
    locator_json TEXT NOT NULL DEFAULT '{}',
    page_index INTEGER NOT NULL DEFAULT 0,
    page_count INTEGER NOT NULL DEFAULT 0,
    scroll_percent REAL NOT NULL DEFAULT 0,
    position_seconds REAL NOT NULL DEFAULT 0,
    duration_seconds REAL NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'reading',
    last_read_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    device_id TEXT NOT NULL DEFAULT '',
    revision INTEGER NOT NULL DEFAULT 1,
    deleted_at TEXT NOT NULL DEFAULT '',
    retain_outside_library INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_files_series ON files(series);

CREATE INDEX idx_files_title ON files(title);

CREATE INDEX idx_files_title_nocase ON files(title COLLATE NOCASE);

CREATE INDEX idx_files_writer ON files(writer);

CREATE INDEX idx_files_path ON files(path);

CREATE INDEX idx_files_path_nocase ON files(path COLLATE NOCASE);

CREATE INDEX idx_text_metadata_paths_hash ON text_metadata_paths(content_hash);

CREATE INDEX idx_dup_target_folder ON dup_target_index(target_folder);

CREATE INDEX idx_dup_target_name ON dup_target_index(name);

CREATE INDEX idx_library_scan_status ON library_scan_state(status);

CREATE INDEX idx_library_folders_parent ON library_folders(library_path, parent_path, name);

CREATE INDEX idx_library_folders_path ON library_folders(folder_path);

CREATE INDEX idx_reading_states_recent ON reading_states(deleted_at, last_read_at DESC);

CREATE TRIGGER files_format_dirty_ai AFTER INSERT ON files
    WHEN REPLACE(UPPER(TRIM(COALESCE(new.format, ''))), '.', '') IN ('ZIP', 'CBZ', 'RAR', 'CBR', '7Z', 'CB7', 'PDF', 'EPUB', 'TXT', '3GP', 'AAC', 'AIF', 'AIFF', 'AMR', 'CAF', 'FLAC', 'M4A', 'M4B', 'MP3', 'OGA', 'OGG', 'OPUS', 'WAV', 'WAVE', 'WEBM')
    BEGIN
        INSERT INTO library_meta(key, value) VALUES ('file_format_sanitization', '')
        ON CONFLICT(key) DO UPDATE SET value = '';
    END;

CREATE TRIGGER files_format_dirty_au AFTER UPDATE OF format ON files
    WHEN REPLACE(UPPER(TRIM(COALESCE(new.format, ''))), '.', '') IN ('ZIP', 'CBZ', 'RAR', 'CBR', '7Z', 'CB7', 'PDF', 'EPUB', 'TXT', '3GP', 'AAC', 'AIF', 'AIFF', 'AMR', 'CAF', 'FLAC', 'M4A', 'M4B', 'MP3', 'OGA', 'OGG', 'OPUS', 'WAV', 'WAVE', 'WEBM')
    BEGIN
        INSERT INTO library_meta(key, value) VALUES ('file_format_sanitization', '')
        ON CONFLICT(key) DO UPDATE SET value = '';
    END;

CREATE TABLE reading_lists (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    name_key TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE reading_list_members (
    list_id TEXT NOT NULL REFERENCES reading_lists(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    added_at TEXT NOT NULL,
    is_directory INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (list_id, path)
);

CREATE INDEX idx_reading_list_members_path ON reading_list_members(path);

CREATE TABLE reading_file_activity (
    path TEXT PRIMARY KEY,
    added_at TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL DEFAULT '',
    metadata_updated_at TEXT NOT NULL DEFAULT ''
);

CREATE INDEX idx_reading_activity_added_path ON reading_file_activity(added_at DESC, path);

CREATE INDEX idx_reading_activity_updated_path ON reading_file_activity(updated_at DESC, path);

CREATE TRIGGER reading_activity_insert AFTER INSERT ON files BEGIN
    INSERT OR IGNORE INTO reading_file_activity(path, added_at, updated_at)
    VALUES (new.path,
        CASE WHEN new.mtime > 0 THEN COALESCE(strftime('%Y-%m-%dT%H:%M:%fZ', new.mtime, 'unixepoch'), '') ELSE '' END,
        CASE WHEN new.mtime > 0 THEN COALESCE(strftime('%Y-%m-%dT%H:%M:%fZ', new.mtime, 'unixepoch'), '') ELSE '' END);
END;

CREATE TRIGGER reading_activity_update AFTER UPDATE OF mtime ON files
WHEN old.mtime IS NOT new.mtime BEGIN
    INSERT INTO reading_file_activity(path, added_at, updated_at)
    VALUES (new.path, '',
        CASE WHEN new.mtime > 0 THEN COALESCE(strftime('%Y-%m-%dT%H:%M:%fZ', new.mtime, 'unixepoch'), '') ELSE '' END)
    ON CONFLICT(path) DO UPDATE SET updated_at = MAX(excluded.updated_at, metadata_updated_at);
END;

CREATE TABLE reading_activity_events (
    event_id TEXT PRIMARY KEY,
    path TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    ended_at INTEGER NOT NULL,
    reading_epoch_id TEXT NOT NULL DEFAULT 'reading_statistics_epoch_initial_v1'
);

CREATE INDEX idx_reading_activity_events_interval ON reading_activity_events(path, ended_at, started_at);

CREATE TABLE reading_monthly_goals (
    month TEXT PRIMARY KEY,
    books INTEGER NOT NULL DEFAULT 0,
    minutes INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_reading_states_completed ON reading_states(status, deleted_at, updated_at DESC);

CREATE TABLE local_reading_activity_identity (
    id TEXT PRIMARY KEY NOT NULL CHECK(id = 'reading_activity_source'),
    source_id TEXT NOT NULL,
    current_epoch_id TEXT NOT NULL,
    pending_reset_epoch_id TEXT
);

CREATE TABLE synced_reading_activity_days (
    device_id TEXT NOT NULL,
    local_date TEXT NOT NULL,
    duration_seconds INTEGER NOT NULL CHECK(duration_seconds >= 0),
    page_turn_count INTEGER NOT NULL CHECK(page_turn_count >= 0),
    book_keys_json TEXT NOT NULL,
    epoch_id TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK(revision > 0),
    writer_device_id TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT,
    PRIMARY KEY(device_id, local_date),
    CHECK(writer_device_id = device_id)
);

CREATE INDEX idx_synced_reading_activity_days_epoch_date
    ON synced_reading_activity_days(epoch_id, local_date, deleted_at);

CREATE TABLE synced_reading_statistics_resets (
    id TEXT PRIMARY KEY NOT NULL CHECK(id = 'reading_statistics_reset'),
    epoch_id TEXT NOT NULL,
    reset_at TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK(revision > 0),
    writer_device_id TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT CHECK(deleted_at IS NULL)
);

CREATE TABLE reading_daily_activity (
    date TEXT NOT NULL, path TEXT NOT NULL, seconds REAL NOT NULL DEFAULT 0,
    reading_epoch_id TEXT NOT NULL DEFAULT 'reading_statistics_epoch_initial_v1',
    PRIMARY KEY(date, path, reading_epoch_id)
);

CREATE INDEX idx_reading_daily_activity_path ON reading_daily_activity(path);

CREATE TABLE reading_completions (
    month TEXT NOT NULL, path TEXT NOT NULL, date TEXT NOT NULL, completed_at TEXT NOT NULL,
    reading_epoch_id TEXT NOT NULL DEFAULT 'reading_statistics_epoch_initial_v1',
    PRIMARY KEY(month, path, reading_epoch_id)
);

CREATE INDEX idx_reading_completions_path ON reading_completions(path);
