(type_identifier) @type
(primitive_type) @type
(enum_variant name: (identifier) @constant)
(mod_item name: (identifier) @namespace)
(const_item name: (identifier) @constant)
(static_item name: (identifier) @constant)
(lifetime) @lifetime
(label) @lifetime
(parameter pattern: (identifier) @parameter)
(macro_definition name: (identifier) @macro)
(attribute (identifier) @attribute)
(type_parameter name: (type_identifier) @type-parameter)
(const_parameter name: (identifier) @constant)
(field_declaration name: (field_identifier) @field)
(field_expression field: (field_identifier) @field)
(call_expression function: (field_expression field: (field_identifier) @method))
(impl_item body: (declaration_list (function_item name: (identifier) @method)))
(trait_item body: (declaration_list [(function_signature_item name: (identifier) @method) (function_item name: (identifier) @method)]))
(let_declaration pattern: (identifier) @variable)
