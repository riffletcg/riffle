-- How many times a price link was followed, by day, vendor, and product: Riffle's own count
-- of its own links, so no other company counts them. It holds no user and no address, and is
-- inert until it is decided how Riffle is funded.
CREATE TABLE price_link_clicks (
    date date NOT NULL,
    vendor text NOT NULL,
    product_id text NOT NULL,
    clicks integer NOT NULL CHECK (clicks > 0),
    PRIMARY KEY (date, vendor, product_id)
);
SELECT kernel.shared('price_link_clicks', 'SELECT, INSERT, UPDATE');
