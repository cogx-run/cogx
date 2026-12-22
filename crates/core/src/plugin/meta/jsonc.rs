// 宽松 JSONC 规范化：去掉注释与尾逗号，并给无引号键名补引号。

// 把 `#cogx-meta` 文本规范成标准 JSON：去掉 // 与 /* */ 注释、去掉尾逗号、给无引号键名补引号。
//
// 逐字符扫描并维护容器栈：只在对象内、且处于“期待键”位置时才给裸标识符补引号，
// 字符串字面量内部原样保留，避免误改注释符号或键名文本。
pub(super) fn normalize_jsonc(input: &str) -> String {
    enum Container {
        Object,
        Array,
    }

    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut stack: Vec<Container> = Vec::new();
    let mut expect_key = false;
    let mut index = 0;
    while index < chars.len() {
        let current = chars[index];
        // 字符串字面量：原样复制到闭合引号，转义字符一并跳过。
        if current == '"' {
            out.push(current);
            index += 1;
            while index < chars.len() {
                let ch = chars[index];
                out.push(ch);
                index += 1;
                if ch == '\\' && index < chars.len() {
                    out.push(chars[index]);
                    index += 1;
                    continue;
                }
                if ch == '"' {
                    break;
                }
            }
            expect_key = false;
            continue;
        }
        // 行注释与块注释直接丢弃。
        if current == '/' && index + 1 < chars.len() {
            if chars[index + 1] == '/' {
                index += 2;
                while index < chars.len() && chars[index] != '\n' {
                    index += 1;
                }
                continue;
            }
            if chars[index + 1] == '*' {
                index += 2;
                while index + 1 < chars.len() && !(chars[index] == '*' && chars[index + 1] == '/') {
                    index += 1;
                }
                index = (index + 2).min(chars.len());
                continue;
            }
        }
        if current.is_whitespace() {
            out.push(current);
            index += 1;
            continue;
        }
        match current {
            '{' => {
                stack.push(Container::Object);
                expect_key = true;
                out.push(current);
                index += 1;
            }
            '[' => {
                stack.push(Container::Array);
                expect_key = false;
                out.push(current);
                index += 1;
            }
            '}' | ']' => {
                stack.pop();
                expect_key = false;
                out.push(current);
                index += 1;
            }
            ',' => {
                // 尾逗号（后面只剩 } 或 ]）直接丢弃。
                let mut next = index + 1;
                loop {
                    while next < chars.len() && chars[next].is_whitespace() {
                        next += 1;
                    }
                    if next + 1 < chars.len() && chars[next] == '/' && chars[next + 1] == '/' {
                        next += 2;
                        while next < chars.len() && chars[next] != '\n' {
                            next += 1;
                        }
                        continue;
                    }
                    if next + 1 < chars.len() && chars[next] == '/' && chars[next + 1] == '*' {
                        next += 2;
                        while next + 1 < chars.len()
                            && !(chars[next] == '*' && chars[next + 1] == '/')
                        {
                            next += 1;
                        }
                        next = (next + 2).min(chars.len());
                        continue;
                    }
                    break;
                }
                let trailing = next < chars.len() && (chars[next] == '}' || chars[next] == ']');
                if !trailing {
                    out.push(',');
                }
                expect_key = matches!(stack.last(), Some(Container::Object));
                index += 1;
            }
            ':' => {
                expect_key = false;
                out.push(current);
                index += 1;
            }
            _ => {
                if expect_key && (current.is_ascii_alphabetic() || current == '_' || current == '$')
                {
                    let start = index;
                    while index < chars.len()
                        && (chars[index].is_ascii_alphanumeric()
                            || chars[index] == '_'
                            || chars[index] == '$'
                            || chars[index] == '-')
                    {
                        index += 1;
                    }
                    let mut lookahead = index;
                    while lookahead < chars.len() && chars[lookahead].is_whitespace() {
                        lookahead += 1;
                    }
                    let is_key = lookahead < chars.len() && chars[lookahead] == ':';
                    if is_key {
                        out.push('"');
                        out.extend(&chars[start..index]);
                        out.push('"');
                    } else {
                        out.extend(&chars[start..index]);
                    }
                    expect_key = false;
                } else {
                    out.push(current);
                    index += 1;
                }
            }
        }
    }
    out
}
