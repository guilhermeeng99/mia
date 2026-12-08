# Artefatos do MIA no git

Todo artefato do claude.ai do projeto tem a página (e os dados, quando houver banco) guardados aqui, para atualizar ou republicar do zero, até numa outra conta, de qualquer computador que tenha o repositório.

| Artefato | Link | Página | Dados | Capabilities |
|---|---|---|---|---|
| MIA · Cohere × Whisper | https://claude.ai/artifact/YAAkspP8PA9aeuFy4UvmEP | `cohere-vs-whisper/pagina/index.html` | sem banco: os números ficam embutidos no `index.html` (`<script id="data">`) | nenhuma |
| MIA · Notas dos modelos | https://claude.ai/artifact/Q9TtPRp6ZLAWE7xi5e84nJ | `notas-modelos/pagina/` (`index.html`, `tela-a.html` … `tela-d.html`, `mock-a.html` … `mock-d.html` e `img/`, publicados juntos) | sem banco: notas embutidas nas páginas | nenhuma |

## Regra

- Página nova ou alterada sai daqui: editar `<artefato>/pagina/index.html` e publicar esse arquivo no mesmo link. Nunca guardar a fonte só no scratchpad da sessão.
- Depois de qualquer mudança num artefato (linha do banco, página republicada, imagem nova), exportar de novo para cá e fazer commit + push só desses arquivos, na hora.
- Commit só de artefato leva `[skip ci]` na mensagem: um push no `main` dispara o `release.yml`, que publicaria uma versão nova do app sem mudança nenhuma no app.
- Artefato novo ganha uma pasta aqui e uma linha na tabela.

## Exportar a página

`Artifact read` com `url`, `paths` (a lista sai de `Artifact list scope=files`) e `out_dir=doc/artefatos/<artefato>/pagina`. Página de um arquivo só: `path="index.html"`.

## Exportar o banco (quando um artefato tiver)

Para cada coleção, apagar a pasta antiga e listar com `ArtifactData`:

```
rm -rf doc/artefatos/<artefato>/db/<colecao>
ArtifactData list  url=<link>  collection=<colecao>  query={"limit": 1000}  out_dir=doc/artefatos/<artefato>/db
```

## Republicar do git (outro computador ou outra conta)

1. Página: ler a versão no ar do link, depois publicar `doc/artefatos/<artefato>/pagina/index.html` com o mesmo `url`. Numa conta nova, publicar sem `url`, com as mesmas capabilities da tabela, e trocar o link aqui.
2. Banco: `ArtifactData batch` com até 50 entradas `{op: "set", collection, doc_id, file_path}` por chamada.
