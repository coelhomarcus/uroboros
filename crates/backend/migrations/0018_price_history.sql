-- What Steam charged for a game on each day the app asked, so that a wish can say how low it has
-- been. One line a day: the last price seen that day stays. Not part of backups: it is what the app
-- saw, and a restore leaves it as it is.
CREATE TABLE price_history (
    steam_app_id     INTEGER NOT NULL,
    seen_on          DATE    NOT NULL,
    currency         TEXT    NOT NULL,
    current          INTEGER NOT NULL,
    initial          INTEGER NOT NULL,
    discount_percent INTEGER NOT NULL,
    PRIMARY KEY (steam_app_id, seen_on)
);
