from __future__ import annotations

from pathlib import Path

import pytest

from tests.test_functional_module_boundaries import assert_policy_imports


@pytest.mark.parametrize("package", ("operation/runtime", "operation/integration"))
def test_operations_do_not_import_composition_transport_or_local_storage(package: str) -> None:
    root = Path(__file__).parents[1] / "src" / "vault_graph" / package
    assert_policy_imports(root, forbidden=("vault_graph.storage.local",))


