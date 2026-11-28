# SlothSpace Context

## Storage semantics

- **Filesystem observation**: A read-only statement of a node's path, identity, size, type, and scan state. It is not a semantic conclusion.
- **Scan-tree contextual observation**: A deterministic fact collected from explicit node relationships, such as an exact marker, known-root hint, or incomplete ancestor. It is not an ownership, cleanup, or safety conclusion.
- **Collection context**: Explicit caller or fixture hints (for example a known store root) plus a path-matching policy. Its provenance is retained and it is never presented as auto-discovery.
- **Subject**: A stable semantic actor. A display name is not an identity, and different subject kinds must not be collapsed merely because names or paths resemble one another.
- **Workflow subject**: A toolchain or project-workflow actor inferred from scan-tree context, such as pnpm or Cargo. It is informational and is not an installed-application identity or uninstall authority.
- **Application subject**: A Windows installed or portable application identity backed by provenance-preserving application evidence. It is introduced by M4B and remains distinct from workflow subjects and shared components.
- **Application installation**: One observed installed instance of an application subject, scoped by source, user/machine context, version, and installation technology. Multiple installations may refer to one application subject without losing their provenance.
- **Catalog generation**: One bounded, read-only collection of Windows application-source observations. A generation is not a snapshot and must be paired with the scan generation used for path mapping.
- **Stable application identity**: A namespaced identity derived from a structured package, installer, or reviewed-manifest identifier. Display names, publishers, and directories are evidence, not identities by themselves.
- **Semantic assignment**: A non-exclusive connection between one filesystem observation and one subject, including relationship, data type, consequences, and evidence.
- **Relationship**: The nature of a semantic assignment. `associated_with`, `generated_by`, and `shared_by` do not assert exclusive ownership.
- **Data type**: The content role of an artifact, such as dependency, project data, configuration, cache, or unknown.
- **Content classification**: A conclusion about an artifact's role that remains independent from application ownership. An artifact belonging to an application does not imply that it is removable.
- **Shared component**: A runtime or component associated with more than one application or workflow. Its bytes are counted once and it is never forced into exclusive ownership.
- **Consequence**: A user-visible outcome of removing or changing content. It is never an operation permission.
- **Evidence**: A retained, reviewable fact supporting one semantic assessment, including its source and ruleset version.
- **Unknown**: A correct conservative result when evidence is absent, incomplete, conflicting, or outside the supported layout.
- **Action boundary**: The maximum class of operation an assessment can authorize. During core-value validation every assessment is `inform_only`.
