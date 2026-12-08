-- Prove the field limits of the migration before against the rows already kept. Validating a
-- check reads the table without stopping its writes.

ALTER TABLE folders VALIDATE CONSTRAINT name_length;
ALTER TABLE lists VALIDATE CONSTRAINT field_lengths;
ALTER TABLE list_versions VALIDATE CONSTRAINT field_lengths;
ALTER TABLE custom_items VALIDATE CONSTRAINT field_lengths;
