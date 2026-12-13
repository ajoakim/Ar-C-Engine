# 71-01 summary

Done as planned. Findings: Rhai gives no position to a budget stop in a function (system errors take the call-site position), so the error names the function and its definition line; the raw engine without the maths package is needed because disabling symbols does not remove `sin`; the same golden hash came out of the standard and the reduced engine. `cargo deny` needed two scoped licence exceptions.
