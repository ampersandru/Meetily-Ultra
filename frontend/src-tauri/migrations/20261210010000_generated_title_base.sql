-- Preserve the AI title independently of category/date decoration.
ALTER TABLE meetings ADD COLUMN generated_title TEXT;
UPDATE meetings SET generated_title=title WHERE title_is_manual=0
AND title NOT LIKE 'Meeting · %' AND title NOT LIKE 'Meeting %'
AND title NOT IN ('New Meeting','+ New Call');
