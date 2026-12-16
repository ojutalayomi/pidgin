// Import necessary modules and types
use crate::ast::{
    BinaryOp, Expr, FunctionParameter, ImportName, Program, Stmt, TypeAnnotation, UnaryOp,
};
use crate::token::{Token, TokenInfo}; // Import Token and TokenInfo from token.rs // Import AST types

// Define the Parser struct, which will parse tokens into an AST
pub struct Parser {
    tokens: Vec<TokenInfo>, // The list of tokens to parse
    current: usize,         // The current position in the token list
    source: String,         // Source code for error reporting
    file_path: String,      // File path for error reporting
    active_type_params: Vec<String>,
    /// How many loops enclose the current statement (`break`/`continue` need one).
    loop_depth: usize,
}

// Implement methods for the Parser struct
impl Parser {
    // Create a new Parser from a vector of tokens
    pub fn new(tokens: Vec<TokenInfo>) -> Self {
        Self {
            tokens,     // Store the tokens
            current: 0, // Start at the first token
            source: String::new(),
            file_path: String::new(),
            active_type_params: Vec::new(),
            loop_depth: 0,
        }
    }

    // Create a new Parser with source code for better error reporting
    pub fn new_with_source(tokens: Vec<TokenInfo>, source: String, file_path: String) -> Self {
        Self {
            tokens,
            current: 0,
            source,
            file_path,
            active_type_params: Vec::new(),
            loop_depth: 0,
        }
    }

    // Generate a Rust-style error message
    fn error_with_context(&self, message: &str, line: usize, column: usize) -> String {
        let mut error = format!("error: {}\n", message);

        if !self.file_path.is_empty() {
            error.push_str(&format!("   --> {}:{line}:{column}\n", self.file_path));
        }

        // Get the source line if available
        if !self.source.is_empty() {
            let lines: Vec<&str> = self.source.lines().collect();
            if line > 0 && line <= lines.len() {
                let source_line = lines[line - 1];
                error.push_str("    |\n");
                error.push_str(&format!("{line:4} | {source_line}\n"));
                error.push_str(&format!("    | {}^", " ".repeat(column - 1)));
            }
        }

        error
    }

    // Parse the tokens into a Program (AST root)
    pub fn parse(&mut self) -> Result<Program, String> {
        let mut statements = Vec::new(); // Store parsed statements
        while !self.is_at_end() {
            // Loop until all tokens are parsed
            // Skip newlines at the top level
            if self.check(&Token::Newline) {
                self.advance();
                continue;
            }
            // Skip comments at the top level
            if self.check(&Token::Comment) {
                self.advance();
                continue;
            }
            statements.push(self.statement()?); // Parse a statement and add to the list
        }
        Ok(Program { statements }) // Return the program AST
    }

    // Parse a statement
    fn statement(&mut self) -> Result<Stmt, String> {
        let is_pub = self.match_token(&Token::Pub);
        if self.match_token(&Token::Get) {
            // Check for import statement
            return self.import_statement(); // Parse import statement
        }
        if self.match_token(&Token::Class) {
            return self.class_declaration_with_pub(is_pub);
        }
        if self.match_token(&Token::Break) || self.match_token(&Token::Continue) {
            let keyword = self.previous();
            let (word, stmt) = if keyword.token == Token::Break {
                ("break", Stmt::Break)
            } else {
                ("continue", Stmt::Continue)
            };
            if self.loop_depth == 0 {
                return Err(self.error_with_context(
                    &format!("'{word}' can only be used inside a loop"),
                    keyword.line,
                    keyword.column,
                ));
            }
            self.consume(&Token::Semicolon, &format!("Expect ';' after '{word}'."))?;
            return Ok(stmt);
        }
        if self.match_token(&Token::Try) {
            return self.try_statement();
        }
        if self.match_token(&Token::Throw) {
            let value = self.expression()?;
            self.consume(&Token::Semicolon, "Expect ';' after throw value.")?;
            return Ok(Stmt::Throw(value));
        }
        if self.match_token(&Token::Return) {
            // Check for return statement
            return self.return_statement(); // Parse return statement
        }
        if self.match_token(&Token::Print) {
            // Check for print statement
            return self.print_statement("print"); // Parse print statement
        }
        if self.match_token(&Token::PrintLn) {
            // Check for printLn statement
            return self.print_statement("printLn"); // Parse printLn statement
        }
        if self.match_token(&Token::PrintErr) {
            // Check for printErr statement
            return self.print_statement("printErr"); // Parse printErr statement
        }
        if self.match_token(&Token::Let) {
            // Check for variable declaration
            return self.var_declaration_with_pub(is_pub); // Parse variable declaration
        }
        if self.match_token(&Token::Function) {
            // Check for function declaration
            return self.function_declaration_with_pub(is_pub); // Parse function declaration
        }
        if self.match_token(&Token::If) {
            // Check for if statement
            return self.if_statement(); // Parse if statement
        }
        if self.match_token(&Token::While) {
            // Check for while statement
            return self.while_statement(); // Parse while statement
        }
        if self.match_token(&Token::For) {
            // Check for for statement
            return self.for_statement(); // Parse for statement
        }
        if self.match_token(&Token::LeftBrace) {
            // Check for block statement
            return self.block_statement(); // Parse block statement
        }
        self.expression_statement() // Otherwise, parse as expression statement
    }

    fn class_declaration_with_pub(&mut self, pub_flag: bool) -> Result<Stmt, String> {
        let name_token = self.consume_identifier("Expect class name.")?;
        let Token::Identifier(name) = &name_token.token else {
            return Err(self.error_with_context(
                "Expect class name.",
                name_token.line,
                name_token.column,
            ));
        };

        let superclass = if self.match_token(&Token::Extends) {
            let super_token = self.consume_identifier("Expect superclass name after 'extends'.")?;
            let Token::Identifier(super_name) = &super_token.token else {
                return Err(self.error_with_context(
                    "Expect superclass name after 'extends'.",
                    super_token.line,
                    super_token.column,
                ));
            };
            Some(super_name.clone())
        } else {
            None
        };

        self.consume(&Token::LeftBrace, "Expect '{' before class body.")?;

        let mut methods = Vec::new();
        while !self.check(&Token::RightBrace) && !self.is_at_end() {
            if self.check(&Token::Newline) {
                self.advance();
                continue;
            }
            if self.check(&Token::Comment) {
                self.advance();
                continue;
            }

            let is_pub_method = self.match_token(&Token::Pub);
            self.consume(&Token::Function, "Expect 'function' for class method.")?;
            let m = self.function_declaration_with_pub(is_pub_method)?;
            methods.push(m);
        }

        self.consume(&Token::RightBrace, "Expect '}' after class body.")?;
        Ok(Stmt::ClassDeclaration {
            pub_flag,
            name: name.clone(),
            superclass,
            methods,
        })
    }

    // Parse a print statement
    fn print_statement(&mut self, print_type: &str) -> Result<Stmt, String> {
        let has_paren = self.match_token(&Token::LeftParen);
        // Position of the format string, used to locate `{name}` placeholders inside it.
        let (format_line, format_column) = (self.peek().line, self.peek().column);
        let (mut format_expr, mut arguments) = if has_paren {
            // Parenthesized form: print("{}", name3);
            let format_expr = self.expression()?;
            let mut arguments = Vec::new();
            while self.match_token(&Token::Comma) {
                arguments.push(self.expression()?);
            }
            self.consume(&Token::RightParen, "Expect ')' after print arguments.")?;
            (format_expr, arguments)
        } else {
            // Non-parenthesized form: print "{}", name3;
            let format_expr = self.expression()?;
            let mut arguments = Vec::new();
            while self.match_token(&Token::Comma) {
                arguments.push(self.expression()?);
            }
            (format_expr, arguments)
        };

        // Enhancement: If format_expr is a string literal, extract {var} patterns
        if let Expr::String(ref mut s) = format_expr {
            let mut new_args = Vec::new();
            let mut new_s = String::new();
            let mut last = 0;
            for (i, _mat) in s.match_indices('{').collect::<Vec<_>>() {
                if let Some(end) = s[i + 1..].find('}') {
                    let var_name = &s[i + 1..i + 1 + end];
                    // Only allow valid identifier names (so literal text like "{0}" is left alone)
                    let starts_like_identifier = var_name
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_alphabetic() || c == '_');
                    if starts_like_identifier
                        && var_name.chars().all(|c| c.is_alphanumeric() || c == '_')
                    {
                        new_s.push_str(&s[last..i]);
                        new_s.push_str("{}");
                        new_args.push(Expr::Identifier {
                            name: var_name.to_string(),
                            line: format_line,
                            // +1 for the opening quote, +1 for the '{'
                            column: format_column + s[..i].chars().count() + 2,
                        });
                        last = i + end + 2;
                    }
                }
            }
            new_s.push_str(&s[last..]);
            if !new_args.is_empty() {
                *s = new_s;
                // Only add extracted args if not already present
                if arguments.is_empty() {
                    arguments = new_args;
                }
            }
        }

        self.consume(&Token::Semicolon, "Expect ';' after value.")?;
        Ok(match print_type {
            "print" => Stmt::Print {
                format: format_expr,
                arguments,
            },
            "printLn" => Stmt::PrintLn {
                format: format_expr,
                arguments,
            },
            "printErr" => Stmt::PrintErr {
                format: format_expr,
                arguments,
            },
            _ => unreachable!(),
        })
    }

    // Parse a return statement
    fn return_statement(&mut self) -> Result<Stmt, String> {
        let expr = self.expression()?; // Parse the expression to return
        self.consume(&Token::Semicolon, "Expect ';' after return value.")?; // Expect a semicolon
        Ok(Stmt::Return(expr)) // Return a Return statement
    }

    // Parse an import statement
    fn import_statement(&mut self) -> Result<Stmt, String> {
        let mut names = Vec::new();

        // Parse the names to import
        if self.match_token(&Token::LeftBrace) {
            // Multiple names: GET {Alpha,B} from math.pg;
            loop {
                let name_token = self.consume_identifier("Expect identifier in import list")?;
                if let Token::Identifier(name) = &name_token.token {
                    names.push(ImportName {
                        name: name.clone(),
                        line: name_token.line,
                        column: name_token.column,
                    });
                } else {
                    return Err(format!(
                        "Invalid identifier in import list at line {line} column {column}",
                        line = name_token.line,
                        column = name_token.column
                    ));
                }

                if !self.match_token(&Token::Comma) {
                    break;
                }
            }
            self.consume(&Token::RightBrace, "Expect '}' after import list")?;
        } else {
            // Single name: GET Alpha from math.pg;
            let name_token = self.consume_identifier("Expect identifier after GET")?;
            if let Token::Identifier(name) = &name_token.token {
                names.push(ImportName {
                    name: name.clone(),
                    line: name_token.line,
                    column: name_token.column,
                });
            } else {
                return Err(format!(
                    "Invalid identifier after GET at line {line} column {column}",
                    line = name_token.line,
                    column = name_token.column
                ));
            }
        }

        // Parse "from" or "<-" keyword
        let from_token = self.peek();
        match &from_token.token {
            Token::From => {
                self.advance();
            }
            Token::ArrowLeft => {
                self.advance();
            }
            _ => {
                return Err(format!("Expect 'from' or '<-' after import names, got {from_token:?} at line {line} column {column}", from_token = from_token.token, line = from_token.line, column = from_token.column));
            }
        }

        // Parse module path (handle dot notation)
        let mut module_parts = Vec::new();

        // First part of the path
        let first_part = self.consume_identifier("Expect module path")?;
        let module_line = first_part.line;
        let module_column = first_part.column;

        if let Token::Identifier(part) = &first_part.token {
            module_parts.push(part.clone());
        } else {
            return Err(format!(
                "Invalid module path at line {line} column {column}",
                line = first_part.line,
                column = first_part.column
            ));
        }

        // Handle additional parts with dots (e.g., math.pg)
        while self.match_token(&Token::Dot) {
            let part_token =
                self.consume_identifier("Expect identifier after dot in module path")?;
            if let Token::Identifier(part) = &part_token.token {
                module_parts.push(part.clone());
            } else {
                return Err(format!(
                    "Invalid identifier after dot in module path at line {line} column {column}",
                    line = part_token.line,
                    column = part_token.column
                ));
            }
        }

        let module = module_parts.join(".");

        self.consume(&Token::Semicolon, "Expect ';' after import statement")?;

        Ok(Stmt::Import {
            names,
            module,
            module_line,
            module_column,
        })
    }

    fn var_declaration_with_pub(&mut self, pub_flag: bool) -> Result<Stmt, String> {
        let name_token = self.consume_identifier("Expect variable name.")?; // Expect an identifier
        let name = if let Token::Identifier(n) = &name_token.token {
            n.clone() // Get the variable name
        } else {
            return Err(format!(
                "Invalid variable name. at line {line} column {column}",
                line = name_token.line,
                column = name_token.column
            )); // Error if not an identifier
        };

        // Check for optional type annotation: let name: type = ...
        let type_annotation = if self.match_token(&Token::Colon) {
            Some(self.parse_type_annotation()?)
        } else {
            None
        };

        let initializer = if self.match_token(&Token::Assign) {
            // Check for initializer
            Some(self.expression()?) // Parse the initializer expression
        } else {
            None // No initializer
        };
        self.consume(&Token::Semicolon, "Expect ';' after variable declaration.")?; // Expect a semicolon
        Ok(Stmt::VarDeclaration {
            pub_flag,
            name,
            type_annotation,
            initializer,
        }) // Return a VarDeclaration statement
    }

    fn function_declaration_with_pub(&mut self, pub_flag: bool) -> Result<Stmt, String> {
        let name_token = self.consume_identifier("Expect function name.")?; // Expect function name
        let name = if let Token::Identifier(n) = &name_token.token {
            n.clone() // Get the function name
        } else {
            return Err(format!(
                "Invalid function name. at line {line} column {column}",
                line = name_token.line,
                column = name_token.column
            )); // Error if not an identifier
        };

        let (generics, parameters, return_type, body) =
            self.function_rest("function name", false)?;
        Ok(Stmt::FunctionDeclaration {
            pub_flag,
            name,
            generics,
            parameters,
            return_type,
            body,
        }) // Return function declaration
    }

    /// Parse everything after a function's name (or after `function` for an anonymous
    /// function): `<T, ...>(params): ReturnType { body }`.
    #[allow(clippy::type_complexity)]
    fn function_rest(
        &mut self,
        after: &str,
        untyped_params_ok: bool,
    ) -> Result<
        (
            Vec<String>,
            Vec<FunctionParameter>,
            Option<crate::ast::TypeAnnotation>,
            Box<Stmt>,
        ),
        String,
    > {
        // Optional generic params: function name<T, U>(...)
        let generics = if self.match_token(&Token::Less) {
            let mut gens = Vec::new();
            loop {
                let t = self.consume_identifier("Expect generic type parameter name.")?;
                let gen_name = if let Token::Identifier(n) = &t.token {
                    n.clone()
                } else {
                    return Err(self.error_with_context(
                        "Invalid generic parameter name.",
                        t.line,
                        t.column,
                    ));
                };
                if gens.contains(&gen_name) {
                    return Err(self.error_with_context(
                        &format!("Duplicate generic parameter '{gen_name}'."),
                        t.line,
                        t.column,
                    ));
                }
                gens.push(gen_name);
                if !self.match_token(&Token::Comma) {
                    break;
                }
            }
            self.consume(&Token::Greater, "Expect '>' after generic parameters.")?;
            gens
        } else {
            Vec::new()
        };

        self.consume(&Token::LeftParen, &format!("Expect '(' after {after}."))?; // Expect '('

        let mut parameters = Vec::new(); // Store parameters with type annotations

        let prev_type_params = std::mem::replace(&mut self.active_type_params, generics.clone());

        // Parse parameters
        if !self.check(&Token::RightParen) {
            loop {
                let param = self.parse_function_parameter(untyped_params_ok)?; // Parse parameter with optional type
                parameters.push(param);

                if !self.match_token(&Token::Comma) {
                    // Check for comma
                    break; // No comma, end of parameters
                }
            }
        }

        // Validate optional parameters are trailing (no required params after an optional one)
        if parameters.iter().any(|p| p.optional) {
            let first_optional_idx = parameters
                .iter()
                .position(|p| p.optional)
                .unwrap_or(parameters.len());
            if parameters[first_optional_idx..].iter().any(|p| !p.optional) {
                return Err(self.error_with_context(
                    "Optional parameters must be trailing (no required parameters after an optional parameter).",
                    self.previous().line,
                    self.previous().column,
                ));
            }
        }

        self.consume(&Token::RightParen, "Expect ')' after parameters.")?; // Expect ')'

        // Optional return type: function f(x: Integer): Integer { ... }
        let return_type = if self.match_token(&Token::Colon) {
            Some(self.parse_type_annotation()?)
        } else {
            None
        };

        self.consume(&Token::LeftBrace, "Expect '{' before function body.")?; // Expect '{'

        // A loop around the function declaration does not let its body `break`.
        let outer_loop_depth = std::mem::replace(&mut self.loop_depth, 0);
        let mut body_statements = Vec::new(); // Store statements in the function body
        let body_result = (|| {
            while !self.check(&Token::RightBrace) && !self.is_at_end() {
                // Loop until '}' or end
                // Skip newlines in function body
                if self.check(&Token::Newline) {
                    self.advance();
                    continue;
                }
                body_statements.push(self.statement()?); // Parse and add each statement
            }
            self.consume(&Token::RightBrace, "Expect '}' after function body.")
        })();
        self.loop_depth = outer_loop_depth;
        body_result?;

        self.active_type_params = prev_type_params;

        let body = Box::new(Stmt::Block(body_statements)); // Create block statement

        Ok((generics, parameters, return_type, body))
    }

    // Parse an if statement
    fn if_statement(&mut self) -> Result<Stmt, String> {
        self.consume(&Token::LeftParen, "Expect '(' after 'if'.")?; // Expect '('
        let condition = self.expression()?; // Parse the condition expression
        self.consume(&Token::RightParen, "Expect ')' after if condition.")?; // Expect ')'
        let then_branch = Box::new(self.statement()?); // Parse the then branch
        let else_branch = if self.match_token(&Token::Else) {
            // Check for else branch
            Some(Box::new(self.statement()?)) // Parse the else branch
        } else {
            None // No else branch
        };
        Ok(Stmt::If {
            condition,
            then_branch,
            else_branch,
        }) // Return an If statement
    }

    // Parse a while statement
    fn while_statement(&mut self) -> Result<Stmt, String> {
        self.consume(&Token::LeftParen, "Expect '(' after 'while'.")?; // Expect '('
        let condition = self.expression()?; // Parse the condition expression
        self.consume(&Token::RightParen, "Expect ')' after condition.")?; // Expect ')'
        let body = Box::new(self.loop_body()?); // Parse the loop body
        Ok(Stmt::While { condition, body }) // Return a While statement
    }

    /// `try { ... } catch (name) { ... }`
    fn try_statement(&mut self) -> Result<Stmt, String> {
        self.consume(&Token::LeftBrace, "Expect '{' after 'try'.")?;
        let body = Box::new(self.block_statement()?);
        self.consume(&Token::Catch, "Expect 'catch' after try block.")?;
        self.consume(&Token::LeftParen, "Expect '(' after 'catch'.")?;
        let name_token = self.consume_identifier("Expect a variable name for the caught error.")?;
        let Token::Identifier(error_name) = name_token.token else {
            unreachable!("consume_identifier returns an identifier");
        };
        self.consume(&Token::RightParen, "Expect ')' after the error variable.")?;
        self.consume(&Token::LeftBrace, "Expect '{' after catch (...).")?;
        let handler = Box::new(self.block_statement()?);
        Ok(Stmt::Try {
            body,
            error_name,
            handler,
        })
    }

    /// Parse a loop body, where `break` and `continue` are allowed.
    fn loop_body(&mut self) -> Result<Stmt, String> {
        self.loop_depth += 1;
        let body = self.statement();
        self.loop_depth -= 1;
        body
    }

    // Parse a for statement
    fn for_statement(&mut self) -> Result<Stmt, String> {
        self.consume(&Token::LeftParen, "Expect '(' after 'for'.")?; // Expect '('

        // `for (x in items)` / `for (let x in items)`. `in` is only special here, so it
        // stays usable as a variable name elsewhere.
        let skip_let = usize::from(self.check(&Token::Let));
        let is_for_in = matches!(
            (self.peek_ahead(skip_let), self.peek_ahead(skip_let + 1)),
            (Some(Token::Identifier(_)), Some(Token::Identifier(word))) if word == "in"
        );
        if is_for_in {
            if skip_let == 1 {
                self.advance(); // `let`
            }
            let name_token = self.advance();
            let Token::Identifier(variable) = name_token.token else {
                unreachable!("checked above");
            };
            self.advance(); // `in`
            let iterable = self.expression()?;
            self.consume(&Token::RightParen, "Expect ')' after for-in expression.")?;
            let body = Box::new(self.loop_body()?);
            return Ok(Stmt::ForIn {
                variable,
                iterable,
                body,
            });
        }

        // Parse initialization (optional)
        let init = if self.check(&Token::Semicolon) {
            None
        } else {
            Some(Box::new(self.statement()?))
        };

        // Parse condition (optional)
        let condition = if self.check(&Token::Semicolon) {
            None
        } else {
            let cond = self.expression()?;
            self.consume(&Token::Semicolon, "Expect ';' after condition.")?;
            Some(cond)
        };

        // Parse update (optional)
        let update = if self.check(&Token::RightParen) {
            None
        } else {
            let upd = self.expression()?;
            Some(Box::new(upd))
        };

        self.consume(&Token::RightParen, "Expect ')' after for clause.")?; // Expect ')'
        let body = Box::new(self.loop_body()?); // Parse the loop body

        Ok(Stmt::For {
            init,
            condition,
            update,
            body,
        })
    }

    // Parse a block statement (a sequence of statements in braces)
    fn block_statement(&mut self) -> Result<Stmt, String> {
        let mut statements = Vec::new(); // Store statements in the block
        while !self.check(&Token::RightBrace) && !self.is_at_end() {
            // Loop until '}' or end
            // Skip newlines in block
            if self.check(&Token::Newline) {
                self.advance();
                continue;
            }
            statements.push(self.statement()?); // Parse and add each statement
        }
        self.consume(&Token::RightBrace, "Expect '}' after block.")?; // Expect '}'
        Ok(Stmt::Block(statements)) // Return a Block statement
    }

    // Parse an expression statement
    fn expression_statement(&mut self) -> Result<Stmt, String> {
        let expr = self.expression()?; // Parse the expression
        self.consume(&Token::Semicolon, "Expect ';' after expression.")?; // Expect a semicolon
        Ok(Stmt::Expression(expr)) // Return an Expression statement
    }

    // Parse an expression
    fn expression(&mut self) -> Result<Expr, String> {
        self.assignment() // Start with assignment expression
    }

    // Parse an assignment expression
    fn assignment(&mut self) -> Result<Expr, String> {
        let expr = self.logic_or()?; // Parse a logical-or expression
        let compound = [
            (Token::PlusEqual, BinaryOp::Add),
            (Token::MinusEqual, BinaryOp::Subtract),
            (Token::StarEqual, BinaryOp::Multiply),
            (Token::SlashEqual, BinaryOp::Divide),
            (Token::PercentEqual, BinaryOp::Modulo),
        ];
        let operator = if self.match_token(&Token::Assign) {
            Some(None)
        } else {
            compound
                .into_iter()
                .find(|(token, _)| self.match_token(token))
                .map(|(_, op)| Some(op))
        };
        if let Some(compound_op) = operator {
            let op_token = self.previous();
            let (line, column) = (op_token.line, op_token.column);
            let rhs = self.assignment()?; // Right-associative: a = b = c
                                          // `target op= rhs` means `target = target op rhs`
            let value = match compound_op {
                Some(op) => Expr::Binary {
                    left: Box::new(expr.clone()),
                    operator: op,
                    right: Box::new(rhs),
                    line,
                    column,
                },
                None => rhs,
            };
            let value = Box::new(value);
            return match expr {
                Expr::Identifier { name, .. } => Ok(Expr::Assignment {
                    name,
                    value,
                    line,
                    column,
                }),
                Expr::Index { array, index, .. } => Ok(Expr::SetIndex {
                    array,
                    index,
                    value,
                    line,
                    column,
                }),
                Expr::Field { object, name, .. } => Ok(Expr::SetField {
                    object,
                    name,
                    value,
                    line,
                    column,
                }),
                _ => Err(self.error_with_context(
                    "Invalid assignment target: expected a variable, `array[index]` or `object.field`",
                    line,
                    column,
                )),
            };
        }
        // Ternary operator parsing: condition ? then : else
        if self.match_token(&Token::QuestionMark) {
            let then_branch = self.expression()?;
            self.consume(
                &Token::Colon,
                "Expect ':' in ternary expression after '?' branch",
            )?;
            let else_branch = self.expression()?;
            return Ok(Expr::Ternary {
                condition: Box::new(expr),
                then_branch: Box::new(then_branch),
                else_branch: Box::new(else_branch),
            });
        }
        Ok(expr) // Return the parsed expression
    }

    // Parse a logical-or expression (||); binds looser than &&
    fn logic_or(&mut self) -> Result<Expr, String> {
        let mut expr = self.logic_and()?;
        while self.match_token(&Token::PipePipe) {
            let operator_token = self.previous();
            let right = self.logic_and()?;
            expr = Expr::Binary {
                left: Box::new(expr),
                operator: BinaryOp::Or,
                right: Box::new(right),
                line: operator_token.line,
                column: operator_token.column,
            };
        }
        Ok(expr)
    }

    // Parse a logical-and expression (&&); binds looser than ==, !=
    fn logic_and(&mut self) -> Result<Expr, String> {
        let mut expr = self.equality()?;
        while self.match_token(&Token::DoubleAmpersand) {
            let operator_token = self.previous();
            let right = self.equality()?;
            expr = Expr::Binary {
                left: Box::new(expr),
                operator: BinaryOp::And,
                right: Box::new(right),
                line: operator_token.line,
                column: operator_token.column,
            };
        }
        Ok(expr)
    }

    // Parse an equality expression (==, !=)
    fn equality(&mut self) -> Result<Expr, String> {
        let mut expr = self.comparison()?; // Parse comparison expression
        while self.match_token(&Token::Equal) || self.match_token(&Token::NotEqual) {
            // Loop for == or !=
            let previous_token = self.previous();
            let operator = match previous_token.token {
                Token::Equal => BinaryOp::Equal,       // Map to BinaryOp::Equal
                Token::NotEqual => BinaryOp::NotEqual, // Map to BinaryOp::NotEqual
                _ => unreachable!(),                   // Should not happen
            };
            let right = self.comparison()?; // Parse right operand
            expr = Expr::Binary {
                left: Box::new(expr),
                operator,
                right: Box::new(right),
                line: previous_token.line,
                column: previous_token.column,
            };
        }
        Ok(expr) // Return the parsed expression
    }

    // Parse a comparison expression (<, >, <=, >=)
    fn comparison(&mut self) -> Result<Expr, String> {
        let mut expr = self.term()?; // Parse term expression
        while self.match_token(&Token::Less)
            || self.match_token(&Token::LessEqual)
            || self.match_token(&Token::Greater)
            || self.match_token(&Token::GreaterEqual)
        {
            let previous_token = self.previous();
            let operator = match previous_token.token {
                Token::Less => BinaryOp::Less,                 // Map to BinaryOp::Less
                Token::LessEqual => BinaryOp::LessEqual,       // Map to BinaryOp::LessEqual
                Token::Greater => BinaryOp::Greater,           // Map to BinaryOp::Greater
                Token::GreaterEqual => BinaryOp::GreaterEqual, // Map to BinaryOp::GreaterEqual
                _ => unreachable!(),                           // Should not happen
            };
            let right = self.term()?; // Parse right operand
            expr = Expr::Binary {
                left: Box::new(expr),
                operator,
                right: Box::new(right),
                line: previous_token.line,
                column: previous_token.column,
            };
        }
        Ok(expr) // Return the parsed expression
    }

    // Parse a term expression (+, -)
    fn term(&mut self) -> Result<Expr, String> {
        let mut expr = self.factor()?; // Parse factor expression
        while self.match_token(&Token::Plus) || self.match_token(&Token::Minus) {
            let previous_token = self.previous();
            let operator = match previous_token.token {
                Token::Plus => BinaryOp::Add,       // Map to BinaryOp::Add
                Token::Minus => BinaryOp::Subtract, // Map to BinaryOp::Subtract
                _ => unreachable!(),                // Should not happen
            };
            let right = self.factor()?; // Parse right operand
            expr = Expr::Binary {
                left: Box::new(expr),
                operator,
                right: Box::new(right),
                line: previous_token.line,
                column: previous_token.column,
            };
        }
        Ok(expr) // Return the parsed expression
    }

    // Parse a factor expression (*, /, **)
    fn factor(&mut self) -> Result<Expr, String> {
        let mut expr = self.unary()?; // Parse unary expression
        while self.match_token(&Token::Star)
            || self.match_token(&Token::Slash)
            || self.match_token(&Token::Percent)
            || self.match_token(&Token::DoubleAsterisk)
        {
            let previous_token = self.previous();
            let operator = match previous_token.token {
                Token::Star => BinaryOp::Multiply,  // Map to BinaryOp::Multiply
                Token::Slash => BinaryOp::Divide,   // Map to BinaryOp::Divide
                Token::Percent => BinaryOp::Modulo, // Map to BinaryOp::Modulo
                Token::DoubleAsterisk => BinaryOp::Power, // Map to BinaryOp::Power
                _ => unreachable!(),                // Should not happen
            };
            let right = self.unary()?; // Parse right operand
            expr = Expr::Binary {
                left: Box::new(expr),
                operator,
                right: Box::new(right),
                line: previous_token.line,
                column: previous_token.column,
            };
        }
        Ok(expr) // Return the parsed expression
    }

    // Parse a unary expression (-, ++, --)
    fn unary(&mut self) -> Result<Expr, String> {
        if self.match_token(&Token::Bang) {
            let operator = UnaryOp::Not;
            let line = self.previous().line;
            let column = self.previous().column;
            let operand = self.unary()?;
            return Ok(Expr::Unary {
                operator,
                operand: Box::new(operand),
                line,
                column,
            });
        }
        if self.match_token(&Token::Minus) {
            let operator = UnaryOp::Minus; // Only minus is supported
            let operand = self.unary()?; // Parse the operand
            let line = self.previous().line;
            let column = self.previous().column;
            return Ok(Expr::Unary {
                operator,
                operand: Box::new(operand),
                line,
                column,
            });
        }
        if self.match_token(&Token::DoublePlus) {
            let operator = UnaryOp::Increment; // Prefix increment
            let operand = self.unary()?; // Parse the operand
            let line = self.previous().line;
            let column = self.previous().column;
            return Ok(Expr::Unary {
                operator,
                operand: Box::new(operand),
                line,
                column,
            });
        }
        if self.match_token(&Token::DoubleMinus) {
            let operator = UnaryOp::Decrement; // Prefix decrement
            let operand = self.unary()?; // Parse the operand
            let line = self.previous().line;
            let column = self.previous().column;
            return Ok(Expr::Unary {
                operator,
                operand: Box::new(operand),
                line,
                column,
            });
        }
        self.primary() // Otherwise, parse as primary expression
    }

    // Parse a primary expression (literals, identifiers, parenthesized expressions)
    fn primary(&mut self) -> Result<Expr, String> {
        let token = self.advance(); // Get the next token
        let mut expr = match &token.token {
            Token::Number(n) => Ok(Expr::Number(*n)), // Numeric literal
            Token::String(s) => Ok(Expr::String(s.clone())), // String literal
            Token::True => Ok(Expr::Boolean(true)),   // true literal
            Token::False => Ok(Expr::Boolean(false)), // false literal
            Token::Identifier(name) => Ok(Expr::Identifier {
                name: name.clone(),
                line: token.line,
                column: token.column,
            }),
            Token::This => Ok(Expr::This {
                line: token.line,
                column: token.column,
            }),
            Token::Super => {
                self.consume(&Token::Dot, "Expect '.' after 'super'")?;
                let method_token = self.consume_identifier("Expect method name after 'super.'")?;
                let Token::Identifier(method) = &method_token.token else {
                    return Err(self.error_with_context(
                        "Expect method name after 'super.'",
                        method_token.line,
                        method_token.column,
                    ));
                };
                self.consume(&Token::LeftParen, "Expect '(' after super method name.")?;
                let arguments = self.call_arguments(false, "Expect ')' after arguments.")?;
                Ok(Expr::SuperMethodCall {
                    method: method.clone(),
                    arguments,
                    line: token.line,
                    column: token.column,
                })
            }
            Token::New => {
                let name_token = self.consume_identifier("Expect class name after 'new'.")?;
                let Token::Identifier(class_name) = &name_token.token else {
                    return Err(self.error_with_context(
                        "Expect class name after 'new'.",
                        name_token.line,
                        name_token.column,
                    ));
                };
                self.consume(&Token::LeftParen, "Expect '(' after class name.")?;
                let arguments = self.call_arguments(false, "Expect ')' after arguments.")?;
                Ok(Expr::New {
                    class_name: class_name.clone(),
                    arguments,
                    line: token.line,
                    column: token.column,
                })
            }
            Token::LeftParen => {
                let expr = self.expression()?; // Parse the inner expression
                self.consume(&Token::RightParen, "Expect ')' after expression.")?; // Expect ')'
                Ok(expr) // Return the inner expression
            }
            Token::LeftBracket => {
                // Parse fixed-size array: [a, b, c]
                let mut elements = Vec::new();
                if !self.check(&Token::RightBracket) {
                    loop {
                        elements.push(self.expression()?); // Parse array element
                        if !self.match_token(&Token::Comma) {
                            break; // Exit if no more commas
                        }
                    }
                }
                self.consume(&Token::RightBracket, "Expect ']' after array elements.")?; // Expect ']'
                Ok(Expr::FixedArray(elements)) // Return FixedArray expression
            }
            // Object literal: {name: "Ada", "age": 36} (a key followed by ':')
            Token::LeftBrace
                if matches!(
                    (self.peek_ahead(0), self.peek_ahead(1)),
                    (
                        Some(Token::Identifier(_) | Token::String(_)),
                        Some(Token::Colon)
                    )
                ) =>
            {
                let mut fields: Vec<(String, Expr)> = Vec::new();
                loop {
                    let key_token = self.advance();
                    let key = match &key_token.token {
                        Token::Identifier(k) | Token::String(k) => k.clone(),
                        _ => {
                            return Err(self.error_with_context(
                                "Expect a field name (name or \"name\") in object literal.",
                                key_token.line,
                                key_token.column,
                            ))
                        }
                    };
                    self.consume(&Token::Colon, "Expect ':' after field name.")?;
                    let value = self.expression()?;
                    if fields.iter().any(|(k, _)| *k == key) {
                        return Err(self.error_with_context(
                            &format!("Duplicate field '{key}' in object literal."),
                            key_token.line,
                            key_token.column,
                        ));
                    }
                    fields.push((key, value));
                    if !self.match_token(&Token::Comma) || self.check(&Token::RightBrace) {
                        break; // allows a trailing comma
                    }
                }
                self.consume(&Token::RightBrace, "Expect '}' after object fields.")?;
                Ok(Expr::ObjectLiteral(fields))
            }
            // Anonymous function: function(x: Integer) { ... }
            Token::Function => {
                let (generics, parameters, return_type, body) =
                    self.function_rest("'function'", true)?;
                if !generics.is_empty() {
                    return Err(self.error_with_context(
                        "Anonymous functions cannot declare generic type parameters.",
                        token.line,
                        token.column,
                    ));
                }
                Ok(Expr::Lambda {
                    parameters,
                    return_type,
                    body,
                })
            }
            Token::LeftBrace => {
                // Parse dynamic array: {a, b, c}
                let mut elements = Vec::new();
                if !self.check(&Token::RightBrace) {
                    loop {
                        elements.push(self.expression()?); // Parse array element
                        if !self.match_token(&Token::Comma) {
                            break; // Exit if no more commas
                        }
                    }
                }
                self.consume(&Token::RightBrace, "Expect '}' after array elements.")?; // Expect '}'
                Ok(Expr::DynamicArray(elements)) // Return DynamicArray expression
            }
            Token::Nil => Ok(Expr::Nil), // nil literal
            _ => Err(self.error_with_context("Expect expression.", token.line, token.column)), // Error for unexpected tokens
        }?;

        // Check for postfix operators (++, --)
        expr = self.postfix(expr)?;

        // Check for method calls and array indexing
        expr = self.call_and_index(expr)?;

        Ok(expr) // Return the parsed expression
    }

    // Parse postfix expressions (++, --)
    fn postfix(&mut self, mut expr: Expr) -> Result<Expr, String> {
        while self.match_token(&Token::DoublePlus) || self.match_token(&Token::DoubleMinus) {
            let previous_token = self.previous();
            let operator = match previous_token.token {
                Token::DoublePlus => crate::ast::PostfixOp::Increment,
                Token::DoubleMinus => crate::ast::PostfixOp::Decrement,
                _ => unreachable!(),
            };
            expr = Expr::Postfix {
                operand: Box::new(expr),
                operator,
                line: previous_token.line,
                column: previous_token.column,
            };
        }
        Ok(expr)
    }

    // Parse postfix calls, method calls and indexing, in any order and any number:
    // f(x), obj.m(x), arr[i], arr[i].m(), obj.m()[0].n(), ...
    fn call_and_index(&mut self, mut expr: Expr) -> Result<Expr, String> {
        loop {
            if self.check(&Token::LeftParen) {
                let Expr::Identifier { name, line, column } = expr else {
                    let paren = self.peek().clone();
                    return Err(self.error_with_context(
                        "Only named functions can be called; use obj.method(...) for methods.",
                        paren.line,
                        paren.column,
                    ));
                };
                self.advance(); // consume '('
                                // Object() also accepts `key => value` pairs, sugar for `key, value`.
                let arguments =
                    self.call_arguments(name == "Object", "Expect ')' after arguments.")?;
                expr = Expr::FunctionCall {
                    name,
                    arguments,
                    line,
                    column,
                };
            } else if self.match_token(&Token::Dot) {
                let method_token = self.peek().clone();
                let method_name = match &method_token.token {
                    Token::Identifier(name) => name.clone(),
                    Token::Get => "get".to_string(), // Handle 'get' as method name
                    _ => {
                        return Err(self.error_with_context(
                            "Expect method name after '.'.",
                            method_token.line,
                            method_token.column,
                        ))
                    }
                };
                self.advance(); // consume method name
                if !self.match_token(&Token::LeftParen) {
                    // `obj.name` without parentheses reads a field
                    expr = Expr::Field {
                        object: Box::new(expr),
                        name: method_name,
                        line: method_token.line,
                        column: method_token.column,
                    };
                    continue;
                }
                let arguments = self.call_arguments(false, "Expect ')' after method arguments")?;
                expr = Expr::MethodCall {
                    object: Box::new(expr),
                    method: method_name,
                    arguments,
                    line: method_token.line,
                    column: method_token.column,
                };
            } else if self.check(&Token::LeftBracket) {
                let bracket = self.advance(); // consume '['
                let index = self.expression()?;
                self.consume(&Token::RightBracket, "Expect ']' after index.")?;
                expr = Expr::Index {
                    array: Box::new(expr),
                    index: Box::new(index),
                    line: bracket.line,
                    column: bracket.column,
                };
            } else {
                return Ok(expr);
            }
        }
    }

    // Parse comma-separated call arguments after '(' up to and including ')'.
    // With `allow_pairs`, `key => value` is accepted as sugar for `key, value`.
    fn call_arguments(&mut self, allow_pairs: bool, close_msg: &str) -> Result<Vec<Expr>, String> {
        let mut arguments = Vec::new();
        if !self.check(&Token::RightParen) {
            loop {
                arguments.push(self.expression()?);
                if allow_pairs && self.match_token(&Token::AssignRight) {
                    arguments.push(self.expression()?);
                }
                if !self.match_token(&Token::Comma) {
                    break;
                }
            }
        }
        self.consume(&Token::RightParen, close_msg)?;
        Ok(arguments)
    }

    // Check if the current token matches the given token type
    fn check(&self, token_type: &Token) -> bool {
        if self.is_at_end() {
            false // No more tokens
        } else {
            &self.peek().token == token_type // Compare token types
        }
    }

    // Advance and return the current token if it matches the given type
    fn match_token(&mut self, token_type: &Token) -> bool {
        if self.check(token_type) {
            self.advance(); // Move to next token
            true // Matched
        } else {
            false // Not matched
        }
    }

    // Advance and return the current token
    fn advance(&mut self) -> TokenInfo {
        if !self.is_at_end() {
            self.current += 1; // Move to next token
        }
        self.tokens[self.current - 1].clone() // Return the previous token
    }

    // Check if we've reached the end of the token list
    fn is_at_end(&self) -> bool {
        self.peek().token == Token::Eof // True if current token is EOF
    }

    // Peek at the current token without advancing
    /// The token `offset` positions after the current one, if any.
    fn peek_ahead(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.current + offset).map(|t| &t.token)
    }

    fn peek(&self) -> &TokenInfo {
        &self.tokens[self.current] // Return current token
    }

    // Get the previous token
    fn previous(&self) -> TokenInfo {
        self.tokens[self.current - 1].clone() // Return previous token
    }

    // Consume the current token if it matches the expected type, or return an error
    fn consume(&mut self, token_type: &Token, message: &str) -> Result<TokenInfo, String> {
        if self.check(token_type) {
            Ok(self.advance()) // Return the token
        } else {
            let token = self.peek();
            Err(self.error_with_context(message, token.line, token.column))
            // Error if not matched
        }
    }

    // Consume and return an identifier token, or return an error
    fn consume_identifier(&mut self, message: &str) -> Result<TokenInfo, String> {
        let token = self.advance(); // Get the next token
        match &token.token {
            Token::Identifier(_) => Ok(token), // Return if it's an identifier
            Token::Let
            | Token::If
            | Token::Else
            | Token::While
            | Token::For
            | Token::Break
            | Token::Print
            | Token::PrintLn
            | Token::PrintErr
            | Token::Function
            | Token::Class
            | Token::Extends
            | Token::New
            | Token::This
            | Token::Super
            | Token::True
            | Token::False
            | Token::Return
            | Token::Get
            | Token::From
            | Token::Pub
            | Token::IntType
            | Token::FloatType
            | Token::StringType
            | Token::BoolType
            | Token::ArrayType
            | Token::ObjectType
            | Token::DateType
            | Token::NilType => {
                // This is a keyword, which cannot be used as an identifier
                Err(self.error_with_context(
                    &format!(
                        "Cannot use reserved keyword '{:?}' as an identifier",
                        token.token
                    ),
                    token.line,
                    token.column,
                ))
            }
            _ => Err(self.error_with_context(message, token.line, token.column)), // Error otherwise
        }
    }

    // Parse a type annotation with support for union types (Type1 | Type2)
    fn parse_type_annotation(&mut self) -> Result<TypeAnnotation, String> {
        let mut types = vec![self.parse_single_type_annotation()?];

        // Check for union types (Type1 | Type2)
        while self.match_token(&Token::Pipe) {
            let next_type = self.parse_single_type_annotation()?;

            // Validate no duplicate types in union
            if types.contains(&next_type) {
                return Err(format!(
                    "Duplicate type '{}' in union type at line {} column {}",
                    self.type_annotation_to_string(&next_type),
                    self.previous().line,
                    self.previous().column
                ));
            }

            types.push(next_type);
        }

        if types.len() == 1 {
            Ok(types.into_iter().next().unwrap())
        } else {
            Ok(TypeAnnotation::Union(types))
        }
    }

    // Parse a single type annotation
    fn parse_single_type_annotation(&mut self) -> Result<TypeAnnotation, String> {
        let token = self.advance();
        match token.token {
            Token::IntType => Ok(TypeAnnotation::Integer),
            Token::FloatType => Ok(TypeAnnotation::Float),
            Token::StringType => Ok(TypeAnnotation::String),
            Token::BoolType => Ok(TypeAnnotation::Boolean),
            Token::DateType => Ok(TypeAnnotation::Date),
            Token::ObjectType => Ok(TypeAnnotation::Object),
            Token::NilType | Token::Nil => Ok(TypeAnnotation::Nil),
            Token::Function => {
                // Function type: function(Integer, String) -> Boolean
                self.consume(&Token::LeftParen, "Expect '(' after 'function' in a type")?;
                let mut params = Vec::new();
                if !self.check(&Token::RightParen) {
                    loop {
                        params.push(self.parse_single_type_annotation()?);
                        if !self.match_token(&Token::Comma) {
                            break;
                        }
                    }
                }
                self.consume(
                    &Token::RightParen,
                    "Expect ')' after function parameter types",
                )?;
                let ret = if self.match_token(&Token::Arrow) {
                    Some(Box::new(self.parse_single_type_annotation()?))
                } else {
                    None
                };
                Ok(TypeAnnotation::Function(params, ret))
            }
            Token::ArrayType => {
                // Parse array type: array<element_type>
                self.consume(&Token::Less, "Expect '<' after 'array'")?;
                let element_type = self.parse_single_type_annotation()?;
                self.consume(&Token::Greater, "Expect '>' after array element type")?;
                Ok(TypeAnnotation::Array(Box::new(element_type)))
            }
            Token::Identifier(type_name) => {
                // Support for type names as identifiers (Integer, String, etc.)
                match type_name.as_str() {
                    "Integer" => Ok(TypeAnnotation::Integer),
                    "Float" => Ok(TypeAnnotation::Float),
                    "String" => Ok(TypeAnnotation::String),
                    "Boolean" => Ok(TypeAnnotation::Boolean),
                    "Object" => Ok(TypeAnnotation::Object),
                    "Any" => Ok(TypeAnnotation::Any),
                    // A dynamic array: list or list<T>
                    "list" | "List" => {
                        if self.match_token(&Token::Less) {
                            let element = self.parse_single_type_annotation()?;
                            self.consume(&Token::Greater, "Expect '>' after list element type")?;
                            Ok(TypeAnnotation::List(Some(Box::new(element))))
                        } else {
                            Ok(TypeAnnotation::List(None))
                        }
                    }
                    "Date" => Ok(TypeAnnotation::Date),
                    "Nil" => Ok(TypeAnnotation::Nil),
                    _ => {
                        if self.active_type_params.iter().any(|t| t == &type_name) {
                            Ok(TypeAnnotation::TypeVar(type_name))
                        } else {
                            Err(format!(
                                "Unknown type '{}' at line {} column {}",
                                type_name, token.line, token.column
                            ))
                        }
                    }
                }
            }
            _ => Err(format!(
                "Expect type annotation, got {:?} at line {} column {}",
                token.token, token.line, token.column
            )),
        }
    }

    /// Parse a function parameter with optional type annotation
    /// Syntax: name: Type | name?: Type | name: Type1 | Type2
    fn parse_function_parameter(&mut self, untyped_ok: bool) -> Result<FunctionParameter, String> {
        let param_token = self.consume_identifier("Expect parameter name.")?;
        let param_name = if let Token::Identifier(name) = &param_token.token {
            name.clone()
        } else {
            return Err(format!(
                "Invalid parameter name at line {} column {}",
                param_token.line, param_token.column
            ));
        };

        // Check for optional parameter syntax (name?)
        let optional = self.match_token(&Token::QuestionMark);

        // Type annotation is mandatory (name: Type), except in anonymous functions, where
        // the type checker infers it from how the function is used.
        if untyped_ok && !self.check(&Token::Colon) {
            return Ok(FunctionParameter {
                name: param_name,
                type_annotation: None,
                optional,
            });
        }
        if !self.match_token(&Token::Colon) {
            return Err(self.error_with_context(
                &format!(
                    "Parameter '{}' must have an explicit type annotation",
                    param_name
                ),
                self.peek().line,
                self.peek().column,
            ));
        }
        let type_annotation = Some(self.parse_type_annotation()?);

        Ok(FunctionParameter {
            name: param_name,
            type_annotation,
            optional,
        })
    }

    /// Convert TypeAnnotation to string for error messages
    fn type_annotation_to_string(&self, ty: &TypeAnnotation) -> String {
        match ty {
            TypeAnnotation::Integer => "Integer".to_string(),
            TypeAnnotation::Float => "Float".to_string(),
            TypeAnnotation::String => "String".to_string(),
            TypeAnnotation::Boolean => "Boolean".to_string(),
            TypeAnnotation::Object => "Object".to_string(),
            TypeAnnotation::Date => "Date".to_string(),
            TypeAnnotation::Nil => "Nil".to_string(),
            TypeAnnotation::TypeVar(name) => name.clone(),
            TypeAnnotation::Array(inner) => {
                format!("Array<{}>", self.type_annotation_to_string(inner))
            }
            TypeAnnotation::List(Some(inner)) => {
                format!("list<{}>", self.type_annotation_to_string(inner))
            }
            TypeAnnotation::List(None) => "list".to_string(),
            TypeAnnotation::Function(params, ret) => {
                let params: Vec<String> = params
                    .iter()
                    .map(|p| self.type_annotation_to_string(p))
                    .collect();
                match ret {
                    Some(ret) => format!(
                        "function({}) -> {}",
                        params.join(", "),
                        self.type_annotation_to_string(ret)
                    ),
                    None => format!("function({})", params.join(", ")),
                }
            }
            TypeAnnotation::Any => "Any".to_string(),
            TypeAnnotation::Union(types) => types
                .iter()
                .map(|t| self.type_annotation_to_string(t))
                .collect::<Vec<_>>()
                .join(" | "),
        }
    }
}
