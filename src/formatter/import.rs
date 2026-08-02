pub(super) fn normalize_imports(source: &str, project_packages: &[String]) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut imports = Vec::new();
    let mut import_indices = Vec::new();
    let mut in_header = true;
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if is_package_line(trimmed) {
            continue;
        }
        if in_header && trimmed.starts_with("import ") && trimmed.ends_with(';') {
            let value = trimmed
                .trim_end_matches(';')
                .trim_start_matches("import ")
                .trim();
            let (is_static, path) = value
                .strip_prefix("static ")
                .map_or((false, value), |path| (true, path));
            imports.push(Import {
                is_static,
                path: path.to_owned(),
            });
            import_indices.push(index);
            continue;
        }
        if !(trimmed.is_empty()
            || trimmed.starts_with("//")
            || trimmed.starts_with("/*")
            || trimmed.starts_with('*')
            || trimmed.starts_with("package "))
        {
            in_header = false;
        }
    }
    if imports.is_empty() {
        return source.to_owned();
    }

    let package_index = lines.iter().position(|line| is_package_line(line.trim()));
    let first_import = *import_indices.first().unwrap();
    let last_import = *import_indices.last().unwrap();
    let comment_between_imports = first_import < last_import
        && lines[first_import + 1..last_import]
            .iter()
            .any(|line| is_comment_line(line.trim()));
    if comment_between_imports {
        // Reordering around comments can detach documentation from its import.
        // Leave the source intact; check_import_order will still report ordering.
        return source.to_owned();
    }
    imports.sort_by(|left, right| {
        import_group(left, project_packages)
            .cmp(&import_group(right, project_packages))
            .then(left.path.cmp(&right.path))
    });
    let mut result = String::new();
    let mut passed_import_block = false;
    for (index, line) in lines.iter().enumerate() {
        if index == first_import {
            if package_index.is_some() {
                result.push('\n');
            }
            for (position, group) in imports.iter().enumerate() {
                if position > 0
                    && import_group(group, project_packages)
                        != import_group(&imports[position - 1], project_packages)
                {
                    result.push('\n');
                }
                result.push_str("import ");
                if group.is_static {
                    result.push_str("static ");
                }
                result.push_str(&group.path);
                result.push_str(";\n");
            }
            result.push('\n');
        }
        if import_indices.contains(&index) {
            continue;
        }
        if index > first_import && index <= last_import && line.trim().is_empty() {
            continue;
        }
        if package_index.is_some()
            && index > package_index.unwrap()
            && index < first_import
            && line.trim().is_empty()
        {
            continue;
        }
        if index > last_import && !passed_import_block && line.trim().is_empty() {
            continue;
        }
        if index > last_import && !line.trim().is_empty() {
            passed_import_block = true;
        }
        result.push_str(line);
        result.push('\n');
    }
    if !result.ends_with('\n') {
        result.push('\n');
    }
    result
}

#[derive(Debug)]
struct Import {
    is_static: bool,
    path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct ImportGroup {
    is_static: bool,
    category: u8,
    project_index: usize,
}

fn is_package_line(line: &str) -> bool {
    line.starts_with("package ") && line.ends_with(';')
}

fn import_group(import: &Import, project_packages: &[String]) -> ImportGroup {
    if is_jdk_import(&import.path) {
        ImportGroup {
            is_static: import.is_static,
            category: 0,
            project_index: 0,
        }
    } else if let Some(project_index) = project_packages.iter().position(|package| {
        import.path == *package || import.path.starts_with(&format!("{package}."))
    }) {
        ImportGroup {
            is_static: import.is_static,
            category: 2,
            project_index,
        }
    } else {
        ImportGroup {
            is_static: import.is_static,
            category: 1,
            project_index: 0,
        }
    }
}

fn is_jdk_import(path: &str) -> bool {
    path.starts_with("java.") || path.starts_with("javax.")
}

fn is_comment_line(line: &str) -> bool {
    line.starts_with("//") || line.starts_with("/*") || line.starts_with('*')
}
