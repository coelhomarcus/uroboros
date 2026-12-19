-- What the PlayStation Store asked for a product on each day the app looked, as price_history does
-- for Steam. Kept apart because the store knows a game by its product id, not by a number.
CREATE TABLE playstation_price_history (
    product_id       TEXT    NOT NULL,
    seen_on          DATE    NOT NULL,
    currency         TEXT    NOT NULL,
    current          INTEGER NOT NULL,
    initial          INTEGER NOT NULL,
    discount_percent INTEGER NOT NULL,
    PRIMARY KEY (product_id, seen_on)
);
