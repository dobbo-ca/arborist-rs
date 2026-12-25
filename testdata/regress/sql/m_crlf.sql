CREATE SCHEMA app;
CREATE TABLE app.users (id SERIAL PRIMARY KEY, org_id INT REFERENCES app.orgs(id), name VARCHAR(20) NOT NULL DEFAULT 'x');
CREATE TABLE IF NOT EXISTS `orders` (id bigint, user_id bigint, FOREIGN KEY (user_id) REFERENCES app.users (id) ON DELETE CASCADE);
ALTER TABLE orders ADD CONSTRAINT fk_u FOREIGN KEY (user_id) REFERENCES app.users(id);
CREATE OR REPLACE VIEW app.v AS SELECT u.id, count(*) FROM app.users u LEFT JOIN orders o ON o.user_id = u.id WHERE u.id IN (SELECT id FROM app.admins) GROUP BY 1;
CREATE MATERIALIZED VIEW mv AS WITH c AS (SELECT * FROM app.v) SELECT * FROM c;
CREATE FUNCTION app.f(a int) RETURNS int LANGUAGE sql AS $$ SELECT count(*) FROM app.users $$;
CREATE FUNCTION app.g() RETURNS trigger AS $body$ BEGIN INSERT INTO app.audit SELECT * FROM app.users; RETURN NEW; END; $body$ LANGUAGE plpgsql;
CREATE TRIGGER t AFTER INSERT ON app.users FOR EACH ROW EXECUTE FUNCTION app.g();
CREATE INDEX i ON app.users (name);
CREATE TYPE mood AS ENUM ('sad', 'ok');
INSERT INTO app.users (name) VALUES ($tag$a $$ b$tag$), ($$x$$);
UPDATE app.users SET name = 'y' FROM orders WHERE orders.user_id = users.id;
DELETE FROM app.users USING orders;
MERGE INTO t1 USING t2 ON t1.id = t2.id WHEN MATCHED THEN UPDATE SET a = 1;
CREATE PROCEDURE p() LANGUAGE plpgsql AS $$ DECLARE x int; BEGIN SELECT 1 INTO x; END $$;
GO
SELECT [a], "b" FROM [dbo].[T] WITH (NOLOCK);
CREATE TABLE broken (id int,, );
DO $x$ unterminated
