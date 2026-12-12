WITH latest_gens AS (
    SELECT DISTINCT ON (guide_id) id AS generation_id
    FROM rev.guide_embedding_generations
    ORDER BY guide_id, created_at DESC
)
SELECT
    e.id,
    e.guide_id,
    e.chapter_id,
    e.block_id,
    dt.key AS directive_type_key,
    e.chunk_text,
    e.metadata,
    1 - (e.embedding <=> $1::vector(768)) AS similarity
FROM rev.guide_content_embeddings e
JOIN latest_gens lg ON lg.generation_id = e.generation_id
JOIN rev.guide_block_directive_types dt ON dt.id = e.directive_type_id
JOIN rev.guide_embedding_locales el ON el.embedding_id = e.id
JOIN rev.fluent_message_locales fml ON fml.id = el.locale_id
WHERE fml.tag = $3
AND EXISTS (
            SELECT 1
    FROM rev.guide_embedding_tags et
    JOIN rev.guide_tags gt ON gt.id = et.tag_id
    WHERE et.embedding_id = e.id
      AND gt.key = ANY($2::TEXT[])
)
ORDER BY e.embedding <=> $1::vector(768)
LIMIT $4;
