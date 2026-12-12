WITH allowed_guides AS (
    SELECT g.id
    FROM rev.guides g
    JOIN rev.versioned_objects vo ON vo.id = g.versioned_object_id
    JOIN rev.object_paths op ON op.id = vo.path_id
    WHERE op.namespace_company_id = (
        SELECT pop.namespace_company_id
        FROM rev.dispatches d
        JOIN rev.journeys j ON j.id = d.journey_id
        JOIN rev.guides pg ON pg.id = j.guide_id
        JOIN rev.versioned_objects pvo ON pvo.id = pg.versioned_object_id
        JOIN rev.object_paths pop ON pop.id = pvo.path_id
        WHERE d.id = $1::UUID
    )
),
latest_gens AS (
    SELECT DISTINCT ON (geg.guide_id) geg.id AS generation_id
    FROM rev.guide_embedding_generations geg
    JOIN allowed_guides ag ON ag.id = geg.guide_id
    WHERE CARDINALITY($4::UUID[]) = 0
       OR geg.guide_id = ANY($4::UUID[])
    ORDER BY geg.guide_id, geg.created_at DESC
)
SELECT
    e.id,
    e.guide_id,
    e.chapter_id,
    e.block_id,
    dt.key AS directive_type_key,
    e.chunk_text,
    e.metadata,
    1 - (e.embedding <=> $2::vector(768)) AS similarity
FROM rev.guide_content_embeddings e
JOIN latest_gens lg ON lg.generation_id = e.generation_id
JOIN rev.guide_block_directive_types dt ON dt.id = e.directive_type_id
JOIN rev.guide_embedding_locales el ON el.embedding_id = e.id
JOIN rev.fluent_message_locales fml ON fml.id = el.locale_id
WHERE fml.tag = $6::TEXT
AND EXISTS (
            SELECT 1
    FROM rev.guide_embedding_tags et
    JOIN rev.guide_tags gt ON gt.id = et.tag_id
    WHERE et.embedding_id = e.id
      AND gt.key = ANY($7::TEXT[])
)
AND (CARDINALITY($3::UUID[]) = 0
     OR e.block_id != ALL($3::UUID[]))
ORDER BY e.embedding <=> $2::vector(768)
LIMIT $5::INT;
