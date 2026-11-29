SELECT gpd.path_id
FROM rev.guide_path_details gpd
WHERE gpd.namespace_company_id = COALESCE(
        $1::UUID,
        '019e132e-2610-7a4a-b64a-77a49e286ac0'::UUID
    )
  AND (
        gpd.title = $3::TEXT
        OR gpd.slug = rev.slugify(
            COALESCE(
                NULLIF(regexp_replace(NULLIF(btrim($2::TEXT), ''), '^.*/', ''), ''),
                $3::TEXT
            )
        )
    )
ORDER BY (gpd.title = $3::TEXT) DESC, gpd.path_id
LIMIT 1;
