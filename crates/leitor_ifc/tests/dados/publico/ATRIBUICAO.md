# Atribuição dos arquivos de teste de terceiros

Os arquivos `.ifc` desta pasta **não foram modificados**: são cópias byte a byte dos arquivos do repositório
buildingSMART. Foram renomeados (sem espaços) para facilitar os testes. O conteúdo é igual ao do original, conforme os
sha256 da tabela.

## Origem

- Repositório: https://github.com/buildingSMART/Sample-Test-Files
- Commit: `5030f652e85d3e679b392fcb38bfa3328d6d9f79`
- Licença: Creative Commons Attribution 4.0 International (CC BY 4.0), https://creativecommons.org/licenses/by/4.0/legalcode.txt
- Aviso de direitos no arquivo `LICENSE` do repositório: "(C) buildingSMART International Ltd."

Texto de atribuição usado: "(C) buildingSMART International Ltd., arquivos de teste da buildingSMART
(Sample-Test-Files), licenciados sob CC BY 4.0. Fonte: https://github.com/buildingSMART/Sample-Test-Files (commit 5030f652e85d3e679b392fcb38bfa3328d6d9f79)."

Os 5 arquivos `ifc4-referencia-*` são de `IFC 4.0.2.1 (IFC 4 ADD2 TC1)/ISO Spec - ReferenceView_V1.2/` do mesmo repositório.

## Arquivos

| Arquivo aqui | Caminho original no repositório | Bytes | sha256 |
|---|---|---:|---|
| `ifc2x3-building-architecture.ifc` | `IFC 2.3.0.1 (IFC 2x3 TC1)/Simple-Scene/Building-Architecture.ifc` | 92542 | `c4db65ba847f6b369a95d6c54fa11f4750cbe6d59f021934e8923d8d578e5885` |
| `ifc2x3-building-hvac.ifc` | `IFC 2.3.0.1 (IFC 2x3 TC1)/Simple-Scene/Building-Hvac.ifc` | 69893 | `f39478ce12ae2029eed8b565551412a3a4b518d10a8b501bc5e9c2a8a6d78bdb` |
| `ifc2x3-building-structural.ifc` | `IFC 2.3.0.1 (IFC 2x3 TC1)/Simple-Scene/Building-Structural.ifc` | 109012 | `25c09f1ea35dbf51e88b8829c423b9ce13a8264e69c620e932859772937aa25b` |
| `ifc4-building-architecture.ifc` | `IFC 4.0.2.1 (IFC 4 ADD2 TC1)/Simple-Scene/Building-Architecture.ifc` | 142325 | `8790a1e193e82b8e7e7f337ec2633cd40f2120590317a1443503a25b079e2e80` |
| `ifc4-building-hvac.ifc` | `IFC 4.0.2.1 (IFC 4 ADD2 TC1)/Simple-Scene/Building-Hvac.ifc` | 111375 | `2c17ecad2b0fbd3335420ee42ba48963b5a395294e86bcdcfc786ee559f9a344` |
| `ifc4-building-structural.ifc` | `IFC 4.0.2.1 (IFC 4 ADD2 TC1)/Simple-Scene/Building-Structural.ifc` | 185185 | `903b5a005901397aa2b235daf6a60f46c099eae286cb01c815abf0a341707432` |
| `ifc4-referencia-basin-tessellation.ifc` | `IFC 4.0.2.1 (IFC 4 ADD2 TC1)/ISO Spec - ReferenceView_V1.2/basin-tessellation.ifc` | 12131 | `7278769ec5ef35d388819d2f197519061c7f0f68dd43a733f333ddeb74578121` |
| `ifc4-referencia-column-straight-rectangle-tessellation.ifc` | `IFC 4.0.2.1 (IFC 4 ADD2 TC1)/ISO Spec - ReferenceView_V1.2/column-straight-rectangle-tessellation.ifc` | 4594 | `58bb9b2cae96edf2c368de95f526650f3f282e4e7fc37c0065c501bdbeed00a1` |
| `ifc4-referencia-tessellated-item.ifc` | `IFC 4.0.2.1 (IFC 4 ADD2 TC1)/ISO Spec - ReferenceView_V1.2/tessellated-item.ifc` | 5199 | `758974f7d558f11b8d8121816954179def32594ed7eafcd1faae70ee0a8e5946` |
| `ifc4-referencia-tessellation-with-individual-colors.ifc` | `IFC 4.0.2.1 (IFC 4 ADD2 TC1)/ISO Spec - ReferenceView_V1.2/tessellation-with-individual-colors.ifc` | 2593 | `3ab1290207d8538da9d8ebc14826b769eeb79fce7d75aaa85c35ed7a5a8dbd92` |
| `ifc4-referencia-wall-with-opening-and-window.ifc` | `IFC 4.0.2.1 (IFC 4 ADD2 TC1)/ISO Spec - ReferenceView_V1.2/wall-with-opening-and-window.ifc` | 12492 | `73b0e45d931d5dc13bfee5fdc7bd80f796526445458b2de74c4168d209097832` |
| `ifc4x3-building-architecture.ifc` | `IFC 4.3.2.0 (IFC 4.3 ADD2)/Simple-Scene/Building-Architecture.ifc` | 141965 | `96e7103812b15b65eb1fd7802d36b9962833485dce5ead4f440bbf529530881d` |
| `ifc4x3-building-hvac.ifc` | `IFC 4.3.2.0 (IFC 4.3 ADD2)/Simple-Scene/Building-Hvac.ifc` | 111304 | `22891586f153793d098811caec8a510cd404f6c2f1979fb329eeeebc3f475642` |
| `ifc4x3-building-structural.ifc` | `IFC 4.3.2.0 (IFC 4.3 ADD2)/Simple-Scene/Building-Structural.ifc` | 185139 | `db64895488aad4eab082c8292f5632145b0fc864c0642d4fe667404882bacf27` |

## Arquivos grandes do mesmo corpus

Os arquivos grandes não estão no git. O script `crates/leitor_ifc/ferramentas/baixar-corpus.sh` (ou `.ps1`) baixa
os do repositório buildingSMART e os do repositório da comunidade (abaixo) para `target/corpus-ifc/`, conferindo o sha256.

- Repositório da comunidade: https://github.com/buildingsmart-community/Community-Sample-Test-Files, commit
  `e464f801719a0aa108cfcd8fd279f20cd91069ce`, arquivos em Git LFS. Licença CC BY 4.0 conforme o README de cada pasta.
  - `Duplex_A.ifc`: "BSI (2020) \"Duplex Apartment Test Files,\" buildingSMART International", com o URL do repositório.
  - `Clinic_Architectural.ifc` e `Clinic_Structural.ifc`: "BSI (2020) \"Medical-Dental Test Files,\" buildingSMART International", com o URL do repositório.
  - `Esplanades_AR.ifc`: (c) Esplan, http://www.esplan.ee/en, CC BY 4.0.
- Os demais arquivos grandes (`Infra-*`, `Building-Landscaping`, `Infra-*` das versões 2x3, 4 e 4.3) são do repositório
  buildingSMART, na mesma licença e commit.

Schependomlaan **não** é usado: a licença do repositório de origem é só acadêmica.

Modificações: nenhuma no conteúdo. Mudanças de nome de arquivo e de pasta foram feitas por este projeto.
