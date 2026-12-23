# Wishlist

Holding space for stuff that might get implemented or might not.


- Add interactive template selection to CLI
- Add template searching to CLI
  - Maybe; what would we search by?
    - Template name
    - Description (once that field is added to configs)
    - Type -- Single file or directory
    - Filenames of generated files
    - Contents of template files
    - Template variables in config
- CLI flag to output to stdout instead of rendering to a file
  - Directory type templates: Prefix each output with the rendered filepath and a separator sequence
  - Allow a secondary CLI flag to specify the separator sequence to use, default to three dashes (YAML document separator)
