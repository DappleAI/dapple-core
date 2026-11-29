WITH args AS (
    SELECT
        $1::TEXT AS email,
        $6::TEXT AS user_name
),
existing_user AS (
    SELECT u.id
    FROM auth.users u
    JOIN args ON u.email = args.email
    ORDER BY u.id
    LIMIT 1
),
new_user AS (
    INSERT INTO auth.users (name, email)
    SELECT args.user_name, args.email
    FROM args
    WHERE NOT EXISTS (SELECT 1 FROM existing_user)
    RETURNING id
),
target_user AS (
    SELECT id FROM existing_user
    UNION ALL
    SELECT id FROM new_user
),
new_details AS (
    INSERT INTO rev.user_details (user_id)
    SELECT id FROM target_user
    ON CONFLICT (user_id) DO NOTHING
    RETURNING user_id, object_id
),
details AS (
    SELECT user_id, object_id FROM new_details
    UNION ALL
    SELECT ud.user_id, ud.object_id
    FROM rev.user_details ud
    JOIN target_user tu ON tu.id = ud.user_id
),
objs AS (
    INSERT INTO web.api_tokens (user_id, name, token_hash, token_prefix, expires_at)
    SELECT
        d.user_id,
        $4::TEXT,
        $3::BYTEA,
        $5::TEXT,
        $2::TIMESTAMPTZ
    FROM details d
    RETURNING id, user_id, name, token_prefix, expires_at, created_at
)
SELECT
    objs.id AS "id!",
    d.object_id AS "user_id!",
    EXISTS (SELECT 1 FROM new_user) AS "user_created!",
    objs.name AS "name!",
    objs.token_prefix AS "token_prefix!",
    objs.expires_at,
    objs.created_at AS "created_at!"
FROM objs
JOIN details d ON d.user_id = objs.user_id;
