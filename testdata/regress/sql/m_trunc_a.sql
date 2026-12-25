CREATE SCHEMA app;
CREATE TABLE app.users (id SERIAL PRIMARY KEY, org_id INT REFERENCES app.orgs(id), name VARCHAR(20) NOT NULL DEFAULT 'x');
CREATE TABLE IF NOT EXISTS `orders` (id bigint, user_id bigint, FOREIGN KEY (user_id) REFERENCES app.users (id) ON DELETE CASCADE);
ALTER TABLE orders ADD CONSTRAINT fk_u FOREIGN KEY (user_id) REFERENCES app.users(id);
CREATE OR REPLACE VIEW app.v AS SELECT u.id, count(*) FROM app.users u LEFT JOIN orders o ON o.user_id = u.id WHERE u.id I