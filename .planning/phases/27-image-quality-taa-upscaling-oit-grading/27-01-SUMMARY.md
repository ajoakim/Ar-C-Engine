# 27-01 Summary: Tone-map operators, 3D LUT grade and vignette

Requirements: GRADE-01

`grade.rs` (Hable and Neutral operators, `ColorLut`, `GradeSettings`), optional `grade` pass redirecting `composite` to an LDR intermediate, `finish_gpu` tests (4). Inactive grade is bit-identical; goldens unchanged.

Commit: feat(27): tone-map operators, 3D LUT grade and vignette as an optional finishing pass (GRADE-01)
