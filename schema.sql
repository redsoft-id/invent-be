PRAGMA foreign_keys = ON;

-- 1. Master Tables (tr_)
CREATE TABLE IF NOT EXISTS tr_divisions (
    division_id   INTEGER PRIMARY KEY AUTOINCREMENT,
    code VARCHAR(20)  NOT NULL UNIQUE,
    name VARCHAR(100) NOT NULL,
    is_central    BOOLEAN      NOT NULL DEFAULT 0,
    is_active     BOOLEAN      NOT NULL DEFAULT 1,
    created_by    VARCHAR(50)  NOT NULL,
    created_at    TIMESTAMP    NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_by    VARCHAR(50)  NOT NULL,
    updated_at    TIMESTAMP    NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS tr_users (
    user_id     INTEGER PRIMARY KEY AUTOINCREMENT,
    username    VARCHAR(50)  NOT NULL UNIQUE,
    full_name   VARCHAR(100) NOT NULL,
    division_id INTEGER      NOT NULL,
    role        VARCHAR(16)    NOT NULL,
    is_active   BOOLEAN      NOT NULL DEFAULT 1,
    created_by  VARCHAR(50)  NOT NULL,
    created_at  TIMESTAMP    NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_by  VARCHAR(50)  NOT NULL,
    updated_at  TIMESTAMP    NOT NULL DEFAULT CURRENT_TIMESTAMP,
    email       VARCHAR(255),
    FOREIGN KEY (division_id) REFERENCES tr_divisions(division_id)
);

CREATE TABLE IF NOT EXISTS tr_items (
    item_id    INTEGER PRIMARY KEY AUTOINCREMENT,
    sku  VARCHAR(50)  NOT NULL UNIQUE,
    item_name  VARCHAR(150) NOT NULL,
    unit       VARCHAR(20)  NOT NULL,
    is_active  BOOLEAN      NOT NULL DEFAULT 1,
    created_by VARCHAR(50)  NOT NULL,
    created_at TIMESTAMP    NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_by VARCHAR(50)  NOT NULL,
    updated_at TIMESTAMP    NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- 2. Transaction Header Table (ttm_)
CREATE TABLE IF NOT EXISTS ttm_transfers (
    transfer_id      INTEGER PRIMARY KEY AUTOINCREMENT,
    transfer_no      VARCHAR(30) NOT NULL UNIQUE,
    ref_number       VARCHAR(64) NULL,
    transfer_type    VARCHAR(20) NOT NULL CHECK (transfer_type IN ('STOCK_IN', 'TRANSFER', 'CONSUME')),
    from_division_id INTEGER     NULL,
    to_division_id   INTEGER     NULL,
    status           VARCHAR(20) NOT NULL CHECK (status IN ('DRAFT', 'PENDING', 'SENT', 'RECEIVED', 'COMPLETED', 'CANCELLED')),
    sent_by          VARCHAR(50) NULL,
    sent_at          TIMESTAMP   NULL,
    received_by      VARCHAR(50) NULL,
    received_at      TIMESTAMP   NULL,
    notes            TEXT        NULL,
    created_by       VARCHAR(50) NOT NULL,
    created_at       TIMESTAMP   NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_by       VARCHAR(50) NOT NULL,
    updated_at       TIMESTAMP   NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (from_division_id) REFERENCES tr_divisions(division_id),
    FOREIGN KEY (to_division_id)   REFERENCES tr_divisions(division_id)
);

-- 3. Transaction Detail Table (ttd_)
CREATE TABLE IF NOT EXISTS ttd_transfers (
    transfer_detail_id INTEGER PRIMARY KEY AUTOINCREMENT,
    transfer_id        INTEGER        NOT NULL,
    item_id            INTEGER        NOT NULL,
    qty_sent           DECIMAL(12, 2) NOT NULL CHECK (qty_sent > 0),
    qty_received       DECIMAL(12, 2) NULL CHECK (qty_received >= 0),
    notes              VARCHAR(255)   NULL,
    created_by         VARCHAR(50)    NOT NULL,
    created_at         TIMESTAMP      NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_by         VARCHAR(50)    NOT NULL,
    updated_at         TIMESTAMP      NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (transfer_id) REFERENCES ttm_transfers(transfer_id) ON DELETE CASCADE,
    FOREIGN KEY (item_id)     REFERENCES tr_items(item_id)
);

-- 4. Other Transaction Tables (tt_)
CREATE TABLE IF NOT EXISTS tt_inventory (
    inventory_id INTEGER PRIMARY KEY AUTOINCREMENT,
    division_id  INTEGER        NOT NULL,
    item_id      INTEGER        NOT NULL,
    qty_on_hand  DECIMAL(12, 2) NOT NULL DEFAULT 0 CHECK (qty_on_hand >= 0),
    created_by   VARCHAR(50)    NOT NULL,
    created_at   TIMESTAMP      NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_by   VARCHAR(50)    NOT NULL,
    updated_at   TIMESTAMP      NOT NULL DEFAULT CURRENT_TIMESTAMP,
    UNIQUE (division_id, item_id),
    FOREIGN KEY (division_id) REFERENCES tr_divisions(division_id),
    FOREIGN KEY (item_id)     REFERENCES tr_items(item_id)
);

CREATE TABLE IF NOT EXISTS tt_movement (
    movement_id        INTEGER PRIMARY KEY AUTOINCREMENT,
    transfer_id        INTEGER        NOT NULL,
    transfer_detail_id INTEGER        NOT NULL,
    item_id            INTEGER        NOT NULL,
    division_id        INTEGER        NOT NULL,
    movement_type      VARCHAR(20)    NOT NULL CHECK (movement_type IN ('IN', 'TRANSFER_OUT', 'TRANSFER_IN', 'CONSUME')),
    qty_change         DECIMAL(12, 2) NOT NULL,
    qty_before         DECIMAL(12, 2) NOT NULL,
    qty_after          DECIMAL(12, 2) NOT NULL,
    created_by         VARCHAR(50)    NOT NULL,
    created_at         TIMESTAMP      NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_by         VARCHAR(50)    NOT NULL,
    updated_at         TIMESTAMP      NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (transfer_id)        REFERENCES ttm_transfers(transfer_id),
    FOREIGN KEY (transfer_detail_id) REFERENCES ttd_transfers(transfer_detail_id),
    FOREIGN KEY (item_id)            REFERENCES tr_items(item_id),
    FOREIGN KEY (division_id)        REFERENCES tr_divisions(division_id)
);