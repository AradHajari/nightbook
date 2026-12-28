CREATE TABLE projection_projects (project_id TEXT, workspace_root TEXT);
CREATE TABLE orchestration_v2_projection_threads (thread_id TEXT, project_id TEXT, title TEXT, deleted_at TEXT, payload_json TEXT);
CREATE TABLE orchestration_v2_projection_provider_threads (thread_id TEXT, driver TEXT, updated_at TEXT, payload_json TEXT);
CREATE TABLE orchestration_v2_projection_messages (thread_id TEXT, role TEXT, payload_json TEXT);
INSERT INTO projection_projects VALUES ('p', '/work/app');
INSERT INTO orchestration_v2_projection_threads VALUES
  ('t', 'p', 'Modules', NULL, '{"worktreePath": "/gone/worktrees/t3-1"}'),
  ('old', 'p', 'Before it moved', NULL, '{}'),
  ('deleted', NULL, 'Deleted', '2026-03-03', '{}');
INSERT INTO orchestration_v2_projection_provider_threads VALUES
  ('old', 'claudeAgent', '2026-03-01', '{"nativeThreadRef": {"nativeId": "44444444-4444-4444-8444-444444444444"}}'),
  ('deleted', 'claudeAgent', '2026-03-03', '{"nativeThreadRef": {"nativeId": "44444444-4444-4444-8444-444444444444"}}'),
  ('t', 'claudeAgent', '2026-03-02', '{"nativeThreadRef": {"nativeId": "44444444-4444-4444-8444-444444444444"}}');
INSERT INTO orchestration_v2_projection_messages VALUES
  ('t', 'user', '{"createdBy": "user", "text": "Rename the module"}'),
  ('t', 'user', '{"createdBy": "agent", "text": "Check the module"}'),
  ('t', 'user', '{"createdBy": "user", "text": "ok"}'),
  ('t', 'user', '{"createdBy": "agent", "text": "A task has finished"}'),
  ('t', 'user', '{"createdBy": "user", "text": ""}'),
  ('t', 'user', '{"createdBy": "user", "text": null}'),
  ('t', 'user', '{"text": "From nobody"}'),
  ('old', 'user', '{"createdBy": "user", "text": "Said before it moved"}'),
  ('t', 'assistant', '{"createdBy": "agent", "text": "Text T3 made up"}');
