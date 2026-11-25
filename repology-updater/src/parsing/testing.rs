// SPDX-FileCopyrightText: Copyright 2025 Dmitry Marakasov <amdmi3@amdmi3.ru>
// SPDX-License-Identifier: GPL-3.0-or-later

macro_rules! parser_test_ok {
    ($parser:expr, fixture => $fixture_name:literal $(, variant => $variant_name:literal)? $(,)?) => {
        paste::paste! {
            #[test]
            fn [<test_ $fixture_name $( _ $variant_name )?>]() {
                let module_name = std::path::Path::new(file!())
                    .file_stem()
                    .expect("source file names are expected to have stem")
                    .to_str()
                    .expect("source file names are expected to be valid strings");
                let fixture_path = std::path::Path::new(
                        "src/parsing/parsers/fixtures/"
                    )
                    .join(module_name)
                    .join($fixture_name);
                let parser = $parser;
                let mut packages = vec![];
                let res = parser.parse(
                    &fixture_path,
                    &mut |package_maker: $crate::parsing::package_maker::PackageMaker| {
                        packages.push(package_maker.finalize()?);
                        Ok(())
                    }
                ).map(|_| packages);
                insta::assert_debug_snapshot!(res.unwrap());
            }
        }
    };
}

macro_rules! parser_test_err {
    ($parser:expr, fixture => $fixture_name:literal $(, variant => $variant_name:literal)? $(,)?) => {
        paste::paste! {
            #[test]
            fn [<test_ $fixture_name $( _ $variant_name )?>]() {
                let module_name = std::path::Path::new(file!())
                    .file_stem()
                    .expect("source file names are expected to have stem")
                    .to_str()
                    .expect("source file names are expected to be valid strings");
                let fixture_path = std::path::Path::new(
                        "src/parsing/parsers/fixtures/"
                    )
                    .join(module_name)
                    .join($fixture_name);
                let parser = $parser;
                let mut packages = vec![];
                let res = parser.parse(
                    &fixture_path,
                    &mut |package_maker: $crate::parsing::package_maker::PackageMaker| {
                        packages.push(package_maker.finalize()?);
                        Ok(())
                    }
                ).map(|_| packages);
                insta::assert_debug_snapshot!(res.unwrap_err());
            }
        }
    };
}
