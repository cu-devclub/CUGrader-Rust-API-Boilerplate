-- name: CreateExample :one
INSERT INTO examples (
    name, description
) VALUES (
    $1, $2
) RETURNING *;

-- name: GetExampleByID :one
SELECT * FROM examples
WHERE id = $1 LIMIT 1;

-- name: ListExamples :many
SELECT * FROM examples
ORDER BY created_at DESC;

-- name: DeleteExample :exec
DELETE FROM examples
WHERE id = $1;
