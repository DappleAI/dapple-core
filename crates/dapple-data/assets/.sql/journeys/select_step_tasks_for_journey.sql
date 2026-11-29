SELECT
    ps.id AS playbook_stage_id,
    ss.id AS stage_step_id,
    stk.id AS step_task_id,
    t.id AS task_id,
    tpd.name AS task_name,
    tpd.slug AS task_slug
FROM rev.journeys j
JOIN rev.playbook_stages ps ON ps.playbook_id = j.playbook_id
JOIN rev.stage_steps ss ON ss.stage_id = ps.stage_id
JOIN rev.step_tasks stk ON stk.step_id = ss.step_id
JOIN rev.tasks t ON t.id = stk.task_id
JOIN rev.versioned_objects vo ON vo.id = t.versioned_object_id
JOIN rev.task_path_details tpd ON tpd.path_id = vo.path_id
WHERE j.id = $1::UUID
ORDER BY ps.ord, ss.ord, stk.ord;
