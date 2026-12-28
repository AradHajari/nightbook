CREATE TABLE conversation_summaries (conversation_id TEXT, title TEXT, workspace_uris TEXT, parent_conversation_id TEXT);
INSERT INTO conversation_summaries VALUES ('aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa', 'Maps', '["file:///work/my%20maps"]', NULL), ('bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb', '', '[]', 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa');
