//! This module provides configuration specification and parsing for templates.

use std::fmt;
use std::str::FromStr;
use std::fs::read_to_string;
use std::path::Path;
use std::collections::{HashMap, HashSet};
use saphyr::{LoadableYamlNode, YamlOwned, ScalarOwned, YamlEmitter, Yaml, Mapping, Scalar};
use globset::{Glob, GlobSet};
use itertools;
use itertools::Itertools;

// TODO:
// - config string parsing fn
// - config file parsing fn

pub const CONFIG_KEY_DESCRIPTION: &str = "description";
pub const CONFIG_KEY_OUTPUT_TYPE: &str = "type";
pub const CONFIG_KEY_OUTPUT_TOP_LEVEL: &str = "output";
pub const CONFIG_KEY_OUTPUT_FILENAME: &str = "filename";
pub const CONFIG_KEY_OUTPUT_DIRECTORY: &str = "directory";
pub const CONFIG_KEY_INCLUDED_FILES: &str = "include";
pub const CONFIG_KEY_VARIABLES: &str = "variables";

pub const CONFIG_VALUE_OUTPUT_TYPE_FILE: &str = "file";
pub const CONFIG_VALUE_OUTPUT_TYPE_DIRECTORY: &str = "directory";


/// Represents the different output types of a particular template
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateOutputType {
    /// The template renders a single file
    File,

    /// The template renders a directory tree
    Directory,
}

impl fmt::Display for TemplateOutputType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> Result<(), fmt::Error> {
        let strval = match self {
            TemplateOutputType::File => CONFIG_VALUE_OUTPUT_TYPE_FILE,
            TemplateOutputType::Directory => CONFIG_VALUE_OUTPUT_TYPE_DIRECTORY,
        };

        write!(f, "{}", strval)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct TemplateOutputTypeParseError;

impl FromStr for TemplateOutputType {
    type Err = TemplateOutputTypeParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            CONFIG_VALUE_OUTPUT_TYPE_FILE => Ok(TemplateOutputType::File),
            CONFIG_VALUE_OUTPUT_TYPE_DIRECTORY => Ok(TemplateOutputType::Directory),
            _ => Err(TemplateOutputTypeParseError),
        }
    }
}

/// Contains the configuration for a particular template.
#[derive(Clone)]
pub struct TemplateConfig {

    /// The glob matching patterns for files that should be included in the rendered output
    included_file_patterns: GlobSet,

    /// The raw strings used to build the `included_file_patterns` GlobSet.
    ///
    /// Since GlobSet doesn't implement PartialEq and can't be converted back into a list of
    /// strings, we need to keep this around to allow for comparing configs and producing an output
    /// config string.
    _internal_included_file_patterns: HashSet<Glob>,

    /// This maps variable names to default values.
    variables: HashMap<String, String>,

    /// What this template outputs when it does rendering: a single file, or a directory tree of
    /// files.
    output_type: TemplateOutputType,

    // Output::Filename: string; the default name of the file to write the rendered file template to
    /// The filename to render this template to, if the output type is [TemplateOutputType::File],
    /// otherwise None.
    output_filename: Option<String>,

    // Output::Directory: string; the default name of the directory to write the rendered directory template to
    /// The directory to render this template to, if the output type is
    /// [TemplateOutputType::Directory], otherwise None.
    output_directory: Option<String>,

    /// The user-readable description of the template.
    description: String,
}

impl TemplateConfig {
    /// Creates a new, empty template configuration.
    pub fn new() -> Self {
        Self {
            included_file_patterns: GlobSet::empty(),
            _internal_included_file_patterns: HashSet::new(),
            variables: HashMap::new(),
            output_type: TemplateOutputType::File,
            output_filename: None,
            output_directory: None,
            description: String::new(),
        }
    }

    /// Returns the template configuration rendered to a string.
    pub fn render_config_file(&self) -> Result<String, saphyr::EmitError> {
        let mut output = String::new();

        let res = self.render_config_file_to_writer(&mut output);

        match res {
            Ok(()) => Ok(output),
            Err(error) => Err(error),
        }
    }

    pub fn render_config_file_to_writer<'a>(&self, mut writer: &'a mut dyn fmt::Write) -> Result<(), saphyr::EmitError> {
        let mut top_level_mapping = Mapping::with_capacity(5);

        // Render the template description
        let description_key = Yaml::Value(Scalar::String(CONFIG_KEY_DESCRIPTION.into()));
        let description_value = Yaml::Value(Scalar::String(self.description.clone().into()));
        top_level_mapping.insert(description_key, description_value);

        // Render the output type
        let output_type_key = Yaml::Value(Scalar::String(CONFIG_KEY_OUTPUT_TYPE.into()));
        let output_type_value = Yaml::Value(Scalar::String(self.output_type.to_string().into()));
        top_level_mapping.insert(output_type_key, output_type_value);

        // Render the output filename/directory
        let (key, value) = match self.output_type {
            TemplateOutputType::File => (CONFIG_KEY_OUTPUT_FILENAME, self.output_filename.clone().unwrap_or_else(|| String::new())),
            TemplateOutputType::Directory => (CONFIG_KEY_OUTPUT_DIRECTORY, self.output_directory.clone().unwrap_or_else(|| String::new())),
        };

        let mut output_filename_dirname_mapping = Mapping::with_capacity(1);
        let output_name_key = Yaml::Value(Scalar::String(key.into()));
        let output_name_value = Yaml::Value(Scalar::String(value.into()));
        output_filename_dirname_mapping.insert(output_name_key, output_name_value);

        let output_output_key = Yaml::Value(Scalar::String(CONFIG_KEY_OUTPUT_TOP_LEVEL.into()));
        let output_output_value = Yaml::Mapping(output_filename_dirname_mapping);
        top_level_mapping.insert(output_output_key, output_output_value);

        // Render the included file patterns
        match self._internal_included_file_patterns.len() {
            0 => {},
            1 => {
                let pattern = self._internal_included_file_patterns
                    .iter()
                    .next()
                    .map_or_default(|glob| {
                        glob.glob()
                    });
                let included_file_patterns_key = Yaml::Value(Scalar::String(CONFIG_KEY_INCLUDED_FILES.into()));
                let included_file_patterns_value = Yaml::Value(Scalar::String(pattern.into()));
                top_level_mapping.insert(included_file_patterns_key, included_file_patterns_value);
            },
            _ => {
                let mut patterns_sequence = Vec::new();
                for pattern in itertools::sorted(self._internal_included_file_patterns.iter().map(|g| g.glob())) {
                    patterns_sequence.push(Yaml::Value(Scalar::String(pattern.into())));
                }
                let included_file_patterns_key = Yaml::Value(Scalar::String(CONFIG_KEY_INCLUDED_FILES.into()));
                let included_file_patterns_value = Yaml::Sequence(patterns_sequence);
                top_level_mapping.insert(included_file_patterns_key, included_file_patterns_value);
            },
        };

        // Render the variables
        match self.variables.len() {
            0 => {},
            count => {
                let mut variables_mapping = Mapping::with_capacity(count);
                self.variables.iter()
                    .sorted_by(|a, b| Ord::cmp(&a.0, &b.0))
                    .for_each(|(key, default)| {
                        let var_key = Yaml::Value(Scalar::String(key.into()));
                        let var_value = Yaml::Value(Scalar::String(default.into()));
                        variables_mapping.insert(var_key, var_value);
                    });

                let variables_key = Yaml::Value(Scalar::String(CONFIG_KEY_VARIABLES.into()));
                let variables_value = Yaml::Mapping(variables_mapping);
                top_level_mapping.insert(variables_key, variables_value);
            },
        };

        // Dump the final config file string
        let doc = Yaml::Mapping(top_level_mapping);
        let mut emitter = YamlEmitter::new(&mut writer);
        emitter.quoted_value(true);
        emitter.dump(&doc)
    }

    /// Sets the matching patterns for files that this template will render.
    pub fn set_included_file_patterns(&mut self, patterns: HashSet<Glob>) -> Result<&mut TemplateConfig, ConfigParseError>{
        let mut builder = GlobSet::builder();
        for glob in patterns.iter() {
            builder.add(glob.clone());
        }
        match builder.build() {
            Ok(globset) => {
                self._internal_included_file_patterns = patterns;
                self.included_file_patterns = globset;
                Ok(self)
            },
            Err(glob_err) => {
                let originating_glob = glob_err.glob().and_then(|s| Some(s.to_string()));
                Err(ConfigParseError::IncludedFileGlobParseError(originating_glob, glob_err.kind().clone()))
            },
        }
    }

    /// Returns whether the given file should be rendered by this template.
    pub fn should_include_file<P: AsRef<Path>>(&self, path: &P) -> bool {
        self.included_file_patterns.is_match(path)
    }

    /// Returns all of the filename patterns to be included.
    pub fn get_included_file_globs(&self) -> HashSet<Glob> {
        self._internal_included_file_patterns.clone()
    }

    /// Returns all of the variables that were declared by this template.
    pub fn get_variables(&self) -> HashSet<String> {
        self.variables.keys().cloned().collect::<HashSet<String>>()
    }

    /// Returns clones of all the (key, default) variable pairs.
    pub fn get_variable_items(&self) -> Vec<(String, String)> {
        self.variables.iter().map(|(k,v)| (k.clone(), v.clone())).collect()
    }

    /// Adds or updates a variable to have a particular default value, which will be used for
    /// rendering if the invoker doesn't override it at render time.
    ///
    /// Returns the previous default value if one was set, None otherwise.
    pub fn add_variable(&mut self, variable_name: String, default: String) -> Option<String> {
        self.variables.insert(variable_name, default)
    }

    /// Updates the output type of the template. If the type is actually changed, this will also
    /// wipe the associated output name (filename or directory).
    pub fn set_output_type(&mut self, output_type: TemplateOutputType) -> &mut Self {
        match (self.output_type, output_type) {
            (TemplateOutputType::File, TemplateOutputType::File) |
            (TemplateOutputType::Directory, TemplateOutputType::Directory) => {},
            (TemplateOutputType::File, _) => {
                self.output_type = output_type;
                self.output_filename = None;
            },
            (TemplateOutputType::Directory, _) => {
                self.output_type = output_type;
                self.output_directory = None;
            }
        };

        self
    }

    /// Returns the output type of the template.
    pub fn get_output_type(&self) -> TemplateOutputType {
        self.output_type
    }

    /// Sets the default output name for a File output template. Does nothing if the output type is
    /// not [TemplateOutputType::File].
    pub fn set_output_filename(&mut self, filename: String) -> &mut Self {
        if self.output_type == TemplateOutputType::File {
            self.output_filename = Some(filename);
        }

        self
    }

    /// Returns a wrapped reference to the output filename, if the output type is [TemplateOutputType::File]. Otherwise returns None.
    pub fn get_output_filename(&self) -> Option<&str> {
        self.output_filename.as_deref()
    }

    /// Sets the default output directory name for a Directory output template. Does nothing if the
    /// output type is not [TemplateOutputType::Directory].
    pub fn set_output_directory(&mut self, directory: String) -> &mut Self {
        if self.output_type == TemplateOutputType::Directory {
            self.output_directory = Some(directory);
        }

        self
    }

    /// Returns a wrapped reference to the output directory, if the output type is [TemplateOutputType::Directory]. Otherwise returns None.
    pub fn get_output_directory(&self) -> Option<&str> {
        self.output_directory.as_deref()
    }

    /// Sets the template description string.
    pub fn set_description(&mut self, description: &str) -> &mut Self {
        self.description = description.to_string();

        self
    }

    /// Returns a reference to the template description string.
    pub fn get_description(&self) -> &str {
        &self.description
    }

    /// Returns the context used for rendering the template. Contains all of the declared
    /// variables and their default values.
    pub fn get_render_context(&self) -> tera::Context {
        let mut context = tera::Context::new();

        for (k, v) in self.variables.iter() {
            context.insert(k, v);
        }

        context
    }
}

impl fmt::Debug for TemplateConfig {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("TemplateConfig")
		 .field("output_type", &self.output_type)
		 .field("output_filename", &self.output_filename)
		 .field("output_directory", &self.output_directory)
		 .field("variables", &self.variables)
		 .finish()
	}
}

impl PartialEq for TemplateConfig {
    fn eq(&self, other: &Self) -> bool {
        (self._internal_included_file_patterns == other._internal_included_file_patterns) &
        (self.variables == other.variables) &
        (self.output_type == other.output_type) &
        (self.output_filename == other.output_filename) &
        (self.output_directory == other.output_directory)
    }
}

impl Eq for TemplateConfig {}

#[derive(Debug, Clone, PartialEq)]
pub enum ConfigParseError {
    YamlParseError(saphyr::ScanError),
    ConfigMustBeAMapping,
    InvalidDescription,
    NoOutputConfig,
    OutputConfigMustBeAMapping,
    NoOutputType,
    InvalidOutputType,
    NoOutputFilename,
    InvalidOutputFilename,
    NoOutputDirectory,
    InvalidOutputDirectory,
    NoIncludedFiles,
    InvalidIncludedFiles,
    TooManyIncludedFileGlobs,
    IncludedFileGlobMustBeString,
    IncludedFileGlobParseError(Option<String>, globset::ErrorKind),
    VariablesMustBeAMapping,
    VariableNameMustBeAString,
    VariableDefaultMustBeAScalar,
}

pub fn parse_config_from_yaml_string(yaml: &str) -> Result<TemplateConfig, ConfigParseError> {

    // Load the YAML
    match YamlOwned::load_from_str(yaml) {
        Err(error) => {
            Err(ConfigParseError::YamlParseError(error))
        },
        Ok(docs) => {
            let config_doc = &docs[0];
            match config_doc {
                YamlOwned::Mapping(mapping) => {
                    let mut config = TemplateConfig::new();
                    // Parse the data
                    // - Description
                    let description = match mapping.get(&YamlOwned::Value(ScalarOwned::String(CONFIG_KEY_DESCRIPTION.to_string()))) {
                        Some(owned_val) => {
                            match owned_val {
                                YamlOwned::Value(ScalarOwned::String(val)) => val.as_str(),
                                _ => return Err(ConfigParseError::InvalidDescription),
                            }
                        },
                        None => &"",
                    };

                    config.set_description(description);

                    // - Output type
                    let output_type = match mapping.get(&YamlOwned::Value(ScalarOwned::String(CONFIG_KEY_OUTPUT_TYPE.to_string()))) {
                        Some(owned_val) => {
                            match owned_val {
                                YamlOwned::Value(ScalarOwned::String(val)) => {
                                    match val.as_str() {
                                        CONFIG_VALUE_OUTPUT_TYPE_FILE => TemplateOutputType::File,
                                        CONFIG_VALUE_OUTPUT_TYPE_DIRECTORY => TemplateOutputType::Directory,
                                        _ => return Err(ConfigParseError::InvalidOutputType),
                                    }
                                },
                                _ => return Err(ConfigParseError::InvalidOutputType),
                            }
                        },
                        None => return Err(ConfigParseError::NoOutputType),
                    };

                    config.set_output_type(output_type);

                    // - Output filename/directory
                    let output_mapping = match mapping.get(&YamlOwned::Value(ScalarOwned::String(CONFIG_KEY_OUTPUT_TOP_LEVEL.to_string()))) {
                        Some(owned_val) => {
                            match owned_val {
                                YamlOwned::Mapping(owned_mapping) => {
                                    owned_mapping
                                },
                                _ => return Err(ConfigParseError::OutputConfigMustBeAMapping),
                            }
                        },
                        None => return Err(ConfigParseError::NoOutputConfig),
                    };

                    match output_type {
                        TemplateOutputType::File => {
                            match output_mapping.get(&YamlOwned::Value(ScalarOwned::String(CONFIG_KEY_OUTPUT_FILENAME.to_string()))) {
                                Some(owned_val) => {
                                    match owned_val {
                                        YamlOwned::Value(ScalarOwned::String(val)) => {
                                            config.set_output_filename(val.clone());
                                        },
                                        _ => return Err(ConfigParseError::InvalidOutputFilename),
                                    }
                                },
                                None => return Err(ConfigParseError::NoOutputFilename),
                            };
                        },
                        TemplateOutputType::Directory => {
                            match output_mapping.get(&YamlOwned::Value(ScalarOwned::String(CONFIG_KEY_OUTPUT_DIRECTORY.to_string()))) {
                                Some(owned_val) => {
                                    match owned_val {
                                        YamlOwned::Value(ScalarOwned::String(val)) => {
                                            config.set_output_directory(val.clone());
                                        },
                                        _ => return Err(ConfigParseError::InvalidOutputDirectory),
                                    }
                                },
                                None => return Err(ConfigParseError::NoOutputDirectory),
                            };
                        },
                    };

                    // - Included files -- These entries are globs to be used for matching, not direct filenames
                    match mapping.get(&YamlOwned::Value(ScalarOwned::String(CONFIG_KEY_INCLUDED_FILES.to_string()))) {
                        Some(owned_val) => {
                            let mut file_globs = HashSet::new();
                            match owned_val {
                                YamlOwned::Value(ScalarOwned::String(val)) => {
                                    match Glob::new(val.as_str()) {
                                        Ok(glob) => file_globs.insert(glob),
                                        Err(glob_err) => {
                                            let originating_glob = glob_err.glob().and_then(|s| Some(s.to_string()));
                                            return Err(ConfigParseError::IncludedFileGlobParseError(originating_glob, glob_err.kind().clone()));
                                        },
                                    };
                                },
                                YamlOwned::Sequence(seq) => {
                                    // If the output type is a File, then there should only be a
                                    // single filename glob provided
                                    if output_type == TemplateOutputType::File {
                                        if seq.len() > 1 {
                                            return Err(ConfigParseError::TooManyIncludedFileGlobs);
                                        }
                                    }

                                    for v in seq {
                                        match v {
                                            YamlOwned::Value(ScalarOwned::String(val)) => {
                                                match Glob::new(val.as_str()) {
                                                    Ok(glob) => file_globs.insert(glob),
                                                    Err(glob_err) => {
                                                        let originating_glob = glob_err.glob().and_then(|s| Some(s.to_string()));
                                                        return Err(ConfigParseError::IncludedFileGlobParseError(originating_glob, glob_err.kind().clone()));
                                                    },
                                                };
                                            },
                                            _ => return Err(ConfigParseError::IncludedFileGlobMustBeString),
                                        };
                                    }
                                },
                                _ => return Err(ConfigParseError::InvalidIncludedFiles),
                            };
                            let res = config.set_included_file_patterns(file_globs);
                            if let Err(error) = res {
                                return Err(error);
                            }
                        },
                        None => return Err(ConfigParseError::NoIncludedFiles),
                    };

                    // - Variables
                    match mapping.get(&YamlOwned::Value(ScalarOwned::String(CONFIG_KEY_VARIABLES.to_string()))) {
                        Some(owned_val) => {
                            match owned_val {
                                YamlOwned::Mapping(variables_mapping) => {
                                    for (variable_name, variable_default_value) in variables_mapping.iter() {
                                        match variable_name {
                                            YamlOwned::Value(ScalarOwned::String(string_var_name)) => {
                                                match variable_default_value {
                                                    YamlOwned::Value(scalar_value) => {
                                                        let var_name_key = string_var_name.to_string();
                                                        match scalar_value {
                                                            ScalarOwned::Null => config.add_variable(var_name_key, "".to_string()),
                                                            ScalarOwned::Boolean(bool_default_value) => config.add_variable(var_name_key, bool_default_value.to_string()),
                                                            ScalarOwned::Integer(int_default_value) => config.add_variable(var_name_key, int_default_value.to_string()),
                                                            ScalarOwned::FloatingPoint(fp_default_value) => config.add_variable(var_name_key, fp_default_value.to_string()),
                                                            ScalarOwned::String(string_default_value) => config.add_variable(var_name_key, string_default_value.to_string()),
                                                        };
                                                    },
                                                    _ => return Err(ConfigParseError::VariableDefaultMustBeAScalar),
                                                };
                                            },
                                            _ => return Err(ConfigParseError::VariableNameMustBeAString),
                                        };
                                    }
                                },
                                _ => return Err(ConfigParseError::VariablesMustBeAMapping),
                            };
                        },
                        None => {},  // Do nothing, variables are not a required field
                    };

                    // All done, return the config
                    Ok(config)
                },
                _ => Err(ConfigParseError::ConfigMustBeAMapping),
            }
        },
    }
}

#[derive(Debug)]
pub enum ConfigParseFromFileError {
    FileReadError(std::io::Error),
    ParseError(ConfigParseError),
}

pub fn parse_config_from_file<P: AsRef<Path>>(path: &P) -> Result<TemplateConfig, ConfigParseFromFileError> {
    match read_to_string(path) {
        Err(read_error) => Err(ConfigParseFromFileError::FileReadError(read_error)),
        Ok(config_str) => {
            match parse_config_from_yaml_string(&config_str) {
                Err(parse_error) => Err(ConfigParseFromFileError::ParseError(parse_error)),
                Ok(config) => Ok(config),
            }
        }
    }
}


#[cfg(test)]
mod test {
    use super::*;

    const SIMPLE_FILE_CONFIG: &str = "
    type: file
    output:
      filename: test.rs
    include: template.rs
    description: A simple file-type configuration
    ";

    const SIMPLE_DIRECTORY_CONFIG: &str = r#"
    type: directory
    output:
      directory: test-dir
    include: "*.rs"
    description: A simple directory-type configuration
    "#;

    const SINGLE_VARIABLE_FILE_CONFIG: &str = "
    type: file
    output:
      filename: test.rs
    include: template.rs
    variables:
      test_var: default value
    description: A simple file-type configuration with a single variable
    ";

    const MULTIPLE_VARIABLE_FILE_CONFIG: &str = "
    type: file
    output:
      filename: test.rs
    include: template.rs
    variables:
      test_var: default value
      another_var: more default
    description: A simple file-type configuration with multiple variables
    ";

    // This is an invalid configuration and should cause overall parsing errors
    const MULTIPLE_INCLUDES_FILE_CONFIG: &str = "
    type: file
    output:
      filename: test.rs
    include:
      - template.rs
      - file.txt
    variables:
      test_var: default value
      another_var: more default
    description: An invalid file-type configuration with too many file includes
    ";

    const MULTIPLE_INCLUDES_DIRECTORY_CONFIG: &str = "
    type: directory
    output:
      directory: test-dir
    include:
      - template.rs
      - file.txt
    variables:
      test_var: default value
      another_var: more default
    description: A simple directory-type configuration with multiple file includes
    ";

    const VALID_CONFIGS: [&str; 5] = [
        SIMPLE_FILE_CONFIG,
        SIMPLE_DIRECTORY_CONFIG,
        SINGLE_VARIABLE_FILE_CONFIG,
        MULTIPLE_VARIABLE_FILE_CONFIG,
        MULTIPLE_INCLUDES_DIRECTORY_CONFIG,
    ];

    #[test]
    pub fn parse_config_works_for_file_type_templates() {
        let config_res = parse_config_from_yaml_string(SIMPLE_FILE_CONFIG);
        assert!(config_res.is_ok());
        
        let config = config_res.unwrap();
        assert_eq!(config.get_output_type(), TemplateOutputType::File, "output type not parsed as File");
        assert_eq!(config.get_output_filename(), Some("test.rs"), "output filename not parsed correctly");
        assert_eq!(config.get_output_directory(), None, "output directory should not be set for File output type");
    }

    #[test]
    pub fn parse_config_works_for_directory_type_templates() {
        let config_res = parse_config_from_yaml_string(SIMPLE_DIRECTORY_CONFIG);
        assert!(config_res.is_ok());
        
        let config = config_res.unwrap();
        assert_eq!(config.get_output_type(), TemplateOutputType::Directory, "output type not parsed as Directory");
        assert_eq!(config.get_output_filename(), None, "output filename should be set for Directory output type");
        assert_eq!(config.get_output_directory(), Some("test-dir"), "output directory not parsed correctly");
    }

    #[test]
    pub fn parse_config_works_for_multiple_variables() {
        let config_res = parse_config_from_yaml_string(MULTIPLE_VARIABLE_FILE_CONFIG);
        assert!(config_res.is_ok());
        
        let config = config_res.unwrap();
        let variables = config.get_variable_items();

        assert_eq!(variables.len(), 2);
        assert!(variables.contains(&("test_var".to_string(), "default value".to_string())));
        assert!(variables.contains(&("another_var".to_string(), "more default".to_string())));
    }

    #[test]
    pub fn parse_config_works_for_multiple_includes_with_directory_type() {
        let config_res = parse_config_from_yaml_string(MULTIPLE_INCLUDES_DIRECTORY_CONFIG);
        assert!(config_res.is_ok());
        
        let config = config_res.unwrap();
        let patterns = config.get_included_file_globs();

        assert_eq!(patterns.len(), 2);
        assert!(patterns.contains(&Glob::new("template.rs").unwrap()));
        assert!(patterns.contains(&Glob::new("file.txt").unwrap()));
    }

    #[test]
    pub fn parse_config_fails_for_multiple_includes_with_file_type() {
        let config_res = parse_config_from_yaml_string(MULTIPLE_INCLUDES_FILE_CONFIG);
        assert!(config_res.is_err());

        assert_eq!(config_res.unwrap_err(), ConfigParseError::TooManyIncludedFileGlobs);
    }

    #[test]
    pub fn config_render_config_file_produces_matching_config() {
        for config_str in VALID_CONFIGS {
            let config_res = parse_config_from_yaml_string(config_str);
            assert!(config_res.is_ok(), "initial config didn't parse correctly");

            let original_config = config_res.unwrap();
            let rendered_config_str_res = original_config.render_config_file();
            assert!(rendered_config_str_res.is_ok(), "config didn't render properly: {:?}", rendered_config_str_res.unwrap_err());

            let rendered_config_str = rendered_config_str_res.unwrap();

            let config_res = parse_config_from_yaml_string(&rendered_config_str);
            assert!(config_res.is_ok(), "rendered config didn't parse correctly: {:?}", rendered_config_str);

            let new_config = config_res.unwrap();

            assert_eq!(new_config, original_config, "rendered config doesn't match original config");
        }
    }

    #[test]
    pub fn config_description_and_no_description_both_parse_correctly() {
        for config_str in VALID_CONFIGS {
            let config_res = parse_config_from_yaml_string(config_str);
            assert!(config_res.is_ok(), "initial config didn't parse correctly");

            let mut original_config = config_res.unwrap();

            let original_description = original_config.get_description();

            assert_ne!(original_description, "", "initial config didn't parse the description");

            original_config.set_description("");

            let rendered_config_str_res = original_config.render_config_file();
            assert!(rendered_config_str_res.is_ok(), "config didn't render properly: {:?}", rendered_config_str_res.unwrap_err());

            let rendered_config_str = rendered_config_str_res.unwrap();

            let config_res = parse_config_from_yaml_string(&rendered_config_str);
            assert!(config_res.is_ok(), "rendered config didn't parse correctly: {:?}", rendered_config_str);

            let new_config = config_res.unwrap();
            let new_description = new_config.get_description();

            assert_eq!(new_description, "", "rendered config didn't parse with an empty description");
        }
    }

    #[test]
    pub fn config_set_output_type_works() {
        let mut config = TemplateConfig::new();

        // Baseline default values
        assert_eq!(config.get_output_type(), TemplateOutputType::File);
        assert_eq!(config.get_output_filename(), None);
        assert_eq!(config.get_output_directory(), None);

        let output_name = "abcd";

        // Set the output filename so we can verify that it gets wiped on type change
        config.set_output_filename((&output_name).to_string());
        assert_eq!(config.get_output_filename(), Some(output_name));
        assert_eq!(config.get_output_directory(), None);

        // Call the set function, but don't change the type
        config.set_output_type(TemplateOutputType::File);
        assert_eq!(config.get_output_type(), TemplateOutputType::File);
        // -- The output filename should not change since the type didn't change
        assert_eq!(config.get_output_filename(), Some(output_name));
        assert_eq!(config.get_output_directory(), None);

        // Change the type
        config.set_output_type(TemplateOutputType::Directory);
        assert_eq!(config.get_output_type(), TemplateOutputType::Directory);
        assert_eq!(config.get_output_filename(), None, "output filename should be wiped when type changes from File to Directory");
        assert_eq!(config.get_output_directory(), None);

        // Set the output directory so we can verify it gets wiped on type change
        config.set_output_directory((&output_name).to_string());
        assert_eq!(config.get_output_filename(), None);
        assert_eq!(config.get_output_directory(), Some(output_name));

        // Call the set function, but don't change the type
        config.set_output_type(TemplateOutputType::Directory);
        assert_eq!(config.get_output_type(), TemplateOutputType::Directory);
        assert_eq!(config.get_output_filename(), None);
        // -- The output directory should not change since the type didn't change
        assert_eq!(config.get_output_directory(), Some(output_name));

        // Change the type
        config.set_output_type(TemplateOutputType::File);
        assert_eq!(config.get_output_type(), TemplateOutputType::File);
        assert_eq!(config.get_output_filename(), None);
        assert_eq!(config.get_output_directory(), None, "output directory should be wiped when type changes from Directory to File");
    }

    #[test]
    pub fn config_set_output_filename_works() {
        let mut config = TemplateConfig::new();

        // Baseline default values
        assert_eq!(config.get_output_type(), TemplateOutputType::File);
        assert_eq!(config.get_output_filename(), None);
        assert_eq!(config.get_output_directory(), None);

        let output_name = "abcd";

        // Since the current output type is File, the output filename should be updated
        config.set_output_filename((&output_name).to_string());
        assert_eq!(config.get_output_filename(), Some(output_name));

        // Change the type
        config.set_output_type(TemplateOutputType::Directory);
        assert_eq!(config.get_output_type(), TemplateOutputType::Directory);
        assert_eq!(config.get_output_filename(), None, "output filename should be wiped when type changes from File to Directory");

        // Since the current output type is Directory, the output filename should not be updated
        config.set_output_filename((&output_name).to_string());
        assert_eq!(config.get_output_filename(), None);
    }

    #[test]
    pub fn config_set_output_directory_works() {
        let mut config = TemplateConfig::new();

        // Baseline default values
        assert_eq!(config.get_output_type(), TemplateOutputType::File);
        assert_eq!(config.get_output_filename(), None);
        assert_eq!(config.get_output_directory(), None);

        config.set_output_type(TemplateOutputType::Directory);

        let output_name = "abcd";

        // Since the current output type is Directory, the output filename should be updated
        config.set_output_directory((&output_name).to_string());
        assert_eq!(config.get_output_directory(), Some(output_name));

        // Change the type
        config.set_output_type(TemplateOutputType::File);
        assert_eq!(config.get_output_directory(), None, "output directory should be wiped when type changes from Directory to File");

        // Since the current output type is File, the output filename should not be updated
        config.set_output_directory((&output_name).to_string());
        assert_eq!(config.get_output_directory(), None);
    }
}
