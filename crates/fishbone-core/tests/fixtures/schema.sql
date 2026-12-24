CREATE TABLE db_projects (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    icon TEXT,
    status TEXT NOT NULL DEFAULT 'active',
    createTime TEXT NOT NULL,
    updateTime TEXT NOT NULL
  , directory TEXT, types TEXT, vaultRoot TEXT, category TEXT NOT NULL DEFAULT '', meta TEXT, gitRepoPath TEXT, languages TEXT, memory TEXT);
CREATE TABLE db_requirements (
    id TEXT PRIMARY KEY,
    projectId TEXT NOT NULL,
    title TEXT NOT NULL,
    source TEXT,
    description TEXT,
    priority TEXT NOT NULL,
    status TEXT NOT NULL,
    versionId TEXT,
    createTime TEXT NOT NULL,
    updateTime TEXT NOT NULL
  , category TEXT, tags TEXT, version TEXT, projectTypes TEXT, acceptance TEXT, attachments TEXT, contact TEXT, buildId TEXT, priorityRank INTEGER NOT NULL DEFAULT 9);
CREATE TABLE db_bugs (
    id TEXT PRIMARY KEY,
    projectId TEXT NOT NULL,
    title TEXT NOT NULL,
    source TEXT,
    description TEXT,
    severity TEXT NOT NULL,
    status TEXT NOT NULL,
    versionId TEXT,
    createTime TEXT NOT NULL,
    updateTime TEXT NOT NULL
  , category TEXT, tags TEXT, version TEXT, fixVersion TEXT, reproRate TEXT, environment TEXT, reproSteps TEXT, expected TEXT, actual TEXT, closeReason TEXT, projectTypes TEXT, attachments TEXT, contact TEXT, acceptance TEXT, buildId TEXT, priorityRank INTEGER NOT NULL DEFAULT 9);
CREATE TABLE db_version_builds (
    id TEXT PRIMARY KEY,
    projectId TEXT NOT NULL,
    versionId TEXT NOT NULL,
    kind TEXT NOT NULL,
    buildNumber INTEGER NOT NULL,
    downloadUrl TEXT,
    releasedAt TEXT NOT NULL,
    createTime TEXT NOT NULL,
    updateTime TEXT NOT NULL
  , notes TEXT, status TEXT, channelType TEXT, deviceType TEXT);
CREATE INDEX idx_builds_version ON db_version_builds(versionId, buildNumber);
CREATE TABLE "db_versions" (
        id TEXT PRIMARY KEY,
        projectId TEXT NOT NULL,
        version TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'planning',
        plannedAt TEXT,
        releaseAt TEXT,
        notes TEXT,
        createTime TEXT NOT NULL,
        updateTime TEXT NOT NULL
      , downloadUrl TEXT, channelType TEXT, deviceType TEXT);
CREATE UNIQUE INDEX idx_versions_project_version ON db_versions(projectId, version);
CREATE TABLE db_inspirations (
    id TEXT PRIMARY KEY,
    projectId TEXT NOT NULL,
    content TEXT,
    source TEXT,
    status TEXT NOT NULL DEFAULT 'new',
    tags TEXT,
    requirementId TEXT,
    createTime TEXT NOT NULL,
    updateTime TEXT NOT NULL
  , attachments TEXT, icon TEXT);
CREATE TABLE db_project_categories (name TEXT NOT NULL PRIMARY KEY);
CREATE TABLE db_vault_permissions (
    projectId TEXT NOT NULL,
    path TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'file',
    denyRead INTEGER NOT NULL DEFAULT 0,
    denyWrite INTEGER NOT NULL DEFAULT 0,
    vaultRoot TEXT NOT NULL,
    updateTime TEXT NOT NULL,
    PRIMARY KEY (projectId, path)
  );
CREATE TABLE db_meta (
    key TEXT NOT NULL PRIMARY KEY,
    value TEXT NOT NULL
  );
CREATE INDEX idx_requirements_version ON db_requirements(versionId);
CREATE INDEX idx_bugs_version ON db_bugs(versionId);
CREATE TABLE db_project_repos (
    projectId TEXT NOT NULL,
    path TEXT NOT NULL,
    /* 用户手动添加的标 manual，目录自动发现的标 auto；删除策略不同 */
    source TEXT NOT NULL DEFAULT 'manual',
    updateTime TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'git', parent TEXT,
    PRIMARY KEY (projectId, path)
  );
CREATE TABLE db_materials (
    id TEXT PRIMARY KEY,
    projectId TEXT NOT NULL,
    relPath TEXT NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'other',
    size INTEGER NOT NULL DEFAULT 0,
    mtimeMs INTEGER,
    note TEXT,
    tags TEXT,
    source TEXT,
    createTime TEXT NOT NULL,
    updateTime TEXT NOT NULL
  , folderId TEXT, rating INTEGER, status TEXT, diskKey TEXT, missingPath TEXT);
CREATE UNIQUE INDEX db_materials_uniq ON db_materials(projectId, relPath);
CREATE INDEX db_materials_project ON db_materials(projectId, updateTime);
CREATE TABLE db_material_folders (
    id TEXT PRIMARY KEY,
    projectId TEXT NOT NULL,
    name TEXT NOT NULL,
    parentId TEXT,
    createTime TEXT NOT NULL
  , diskKey TEXT);
CREATE INDEX db_material_folders_project ON db_material_folders(projectId);
CREATE INDEX db_materials_folder ON db_materials(folderId);
CREATE TABLE db_version_copy (
    versionId TEXT NOT NULL,
    projectId TEXT NOT NULL,
    locale TEXT NOT NULL,
    field TEXT NOT NULL,
    text TEXT NOT NULL,
    sourceHash TEXT NOT NULL,
    origin TEXT NOT NULL,
    createTime TEXT NOT NULL,
    updateTime TEXT NOT NULL,
    PRIMARY KEY (versionId, locale, field)
  );
CREATE INDEX idx_version_copy_project ON db_version_copy(projectId);
CREATE INDEX db_materials_update ON db_materials(updateTime);
CREATE TABLE db_saved_apps (
    id TEXT PRIMARY KEY,
    appleId TEXT NOT NULL UNIQUE,
    bundleId TEXT NOT NULL DEFAULT '',
    primaryStorefront TEXT NOT NULL DEFAULT 'us',
    name TEXT NOT NULL DEFAULT '',
    developer TEXT NOT NULL DEFAULT '',
    iconUrl TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    tags TEXT,
    source TEXT NOT NULL DEFAULT '{}',
    addedAt TEXT NOT NULL,
    updatedAt TEXT NOT NULL,
    lastSyncedAt TEXT,
    syncError TEXT
  );
CREATE TABLE db_saved_app_storefronts (
    appleId TEXT NOT NULL,
    country TEXT NOT NULL,
    available INTEGER NOT NULL DEFAULT 1,
    name TEXT NOT NULL DEFAULT '',
    developer TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    releaseNotes TEXT NOT NULL DEFAULT '',
    rating REAL NOT NULL DEFAULT 0,
    ratingCount INTEGER NOT NULL DEFAULT 0,
    price REAL NOT NULL DEFAULT 0,
    currency TEXT NOT NULL DEFAULT '',
    priceText TEXT NOT NULL DEFAULT '',
    genres TEXT,
    primaryGenre TEXT NOT NULL DEFAULT '',
    ageRating TEXT NOT NULL DEFAULT '',
    version TEXT NOT NULL DEFAULT '',
    releaseDate TEXT NOT NULL DEFAULT '',
    updatedAt TEXT NOT NULL DEFAULT '',
    sizeBytes INTEGER NOT NULL DEFAULT 0,
    minOS TEXT NOT NULL DEFAULT '',
    languageCodes TEXT,
    screenshotUrls TEXT,
    ipadScreenshotUrls TEXT,
    artworkUrl TEXT NOT NULL DEFAULT '',
    trackViewUrl TEXT NOT NULL DEFAULT '',
    sellerName TEXT NOT NULL DEFAULT '',
    fetchedAt TEXT NOT NULL,
    PRIMARY KEY(appleId, country)
  );
CREATE TABLE db_saved_app_reviews (
    appleId TEXT NOT NULL,
    country TEXT NOT NULL,
    sort TEXT NOT NULL,
    pageOffset INTEGER NOT NULL,
    nextOffset INTEGER,
    reviews TEXT NOT NULL,
    fetchedAt INTEGER NOT NULL,
    PRIMARY KEY(appleId, country, sort, pageOffset)
  );
CREATE TABLE db_saved_app_versions (
    appleId TEXT NOT NULL,
    country TEXT NOT NULL,
    versions TEXT NOT NULL,
    fetchedAt INTEGER NOT NULL,
    PRIMARY KEY(appleId, country)
  );
CREATE TABLE db_saved_app_translations (
    textHash TEXT NOT NULL,
    target TEXT NOT NULL,
    translated TEXT NOT NULL,
    PRIMARY KEY(textHash, target)
  );
CREATE TABLE db_saved_app_charts (
    country TEXT NOT NULL,
    chart TEXT NOT NULL,
    entries TEXT NOT NULL,
    fetchedAt TEXT NOT NULL,
    source TEXT NOT NULL,
    PRIMARY KEY(country, chart)
  );
CREATE TABLE db_saved_app_ranks (
    appleId TEXT NOT NULL,
    country TEXT NOT NULL,
    chart TEXT NOT NULL,
    rank INTEGER NOT NULL,
    fetchedAt TEXT NOT NULL,
    PRIMARY KEY(appleId, country, chart)
  );
CREATE INDEX idx_saved_apps_apple ON db_saved_apps(appleId);
CREATE INDEX idx_saved_apps_added ON db_saved_apps(addedAt);
CREATE INDEX idx_saved_apps_updated ON db_saved_apps(updatedAt);
CREATE INDEX idx_saved_app_storefronts_country ON db_saved_app_storefronts(country);
CREATE INDEX idx_saved_app_ranks_chart ON db_saved_app_ranks(country, chart);
CREATE TABLE db_discovery (
      section TEXT NOT NULL, id TEXT NOT NULL, data TEXT NOT NULL, PRIMARY KEY(section, id)
    );
CREATE INDEX db_discovery_section ON db_discovery(section);
