package pacote

import (
	"bufio"
	"crypto/cipher"
	"crypto/rand"
	"encoding/binary"
	"errors"
	"fmt"
	"io"

	"golang.org/x/crypto/chacha20poly1305"
	"golang.org/x/crypto/scrypt"
)

// O arquivo .colmeia: um cabeçalho e, depois, o tar.gz. Com senha, o tar.gz
// vai em pedaços cifrados com ChaCha20-Poly1305 e a chave sai da senha pelo
// scrypt (o mesmo desenho do STREAM do age): cada pedaço tem o número dele no
// nonce e o último é marcado, então trocar a ordem, cortar ou mexer em
// qualquer byte faz a leitura recusar o arquivo.

const (
	magia         = "COLMEIA-PACOTE\n"
	versaoFormato = 1
	semSenha      = 0
	comSenha      = 1
	tamPedaco     = 64 << 10
	logN          = 15 // scrypt N = 2^15, r = 8, p = 1
)

var (
	ErrNaoEPacote = errors.New("este arquivo não é um pacote da Colmeia")
	ErrSenha      = errors.New("a senha não abre este pacote")
	ErrPedeSenha  = errors.New("este pacote tem senha")
	ErrCortado    = errors.New("o pacote está incompleto ou foi alterado")
)

func chave(senha string, sal []byte, n int) ([]byte, error) {
	return scrypt.Key([]byte(senha), sal, 1<<n, 8, 1, chacha20poly1305.KeySize)
}

// escritorCifrado junta o que chega em pedaços de 64 KiB e grava cada um selado.
type escritorCifrado struct {
	w        io.Writer
	aead     cipher.AEAD
	buf      []byte
	contador uint64
}

func nonce(contador uint64, ultimo bool) []byte {
	n := make([]byte, chacha20poly1305.NonceSize)
	binary.BigEndian.PutUint64(n[3:11], contador)
	if ultimo {
		n[11] = 1
	}
	return n
}

func (e *escritorCifrado) selar(ultimo bool) error {
	selado := e.aead.Seal(nil, nonce(e.contador, ultimo), e.buf, nil)
	e.contador++
	e.buf = e.buf[:0]
	var tam [4]byte
	binary.BigEndian.PutUint32(tam[:], uint32(len(selado)))
	if _, err := e.w.Write(tam[:]); err != nil {
		return err
	}
	_, err := e.w.Write(selado)
	return err
}

func (e *escritorCifrado) Write(p []byte) (int, error) {
	total := len(p)
	for len(p) > 0 {
		cabe := tamPedaco - len(e.buf)
		if cabe > len(p) {
			cabe = len(p)
		}
		e.buf = append(e.buf, p[:cabe]...)
		p = p[cabe:]
		// Um pedaço cheio só é selado quando chega mais: o último precisa da marca.
		if len(e.buf) == tamPedaco && len(p) > 0 {
			if err := e.selar(false); err != nil {
				return 0, err
			}
		}
	}
	return total, nil
}

func (e *escritorCifrado) Close() error { return e.selar(true) }

type nadaParaFechar struct{ io.Writer }

func (nadaParaFechar) Close() error { return nil }

// Escrever grava o cabeçalho e devolve onde escrever o conteúdo. Close sela o fim.
func Escrever(w io.Writer, senha string) (io.WriteCloser, error) {
	if _, err := io.WriteString(w, magia); err != nil {
		return nil, err
	}
	if senha == "" {
		_, err := w.Write([]byte{versaoFormato, semSenha})
		return nadaParaFechar{w}, err
	}
	sal := make([]byte, 16)
	if _, err := rand.Read(sal); err != nil {
		return nil, err
	}
	k, err := chave(senha, sal, logN)
	if err != nil {
		return nil, err
	}
	aead, err := chacha20poly1305.New(k)
	if err != nil {
		return nil, err
	}
	if _, err := w.Write(append([]byte{versaoFormato, comSenha, logN}, sal...)); err != nil {
		return nil, err
	}
	return &escritorCifrado{w: w, aead: aead, buf: make([]byte, 0, tamPedaco)}, nil
}

type leitorCifrado struct {
	r        *bufio.Reader
	aead     cipher.AEAD
	pronto   []byte
	contador uint64
	fim      bool
}

func (l *leitorCifrado) proximo() error {
	var tam [4]byte
	if _, err := io.ReadFull(l.r, tam[:]); err != nil {
		return ErrCortado
	}
	n := binary.BigEndian.Uint32(tam[:])
	if n < chacha20poly1305.Overhead || n > tamPedaco+chacha20poly1305.Overhead {
		return ErrCortado
	}
	selado := make([]byte, n)
	if _, err := io.ReadFull(l.r, selado); err != nil {
		return ErrCortado
	}
	// Tenta como pedaço do meio e, não abrindo, como o último.
	aberto, err := l.aead.Open(nil, nonce(l.contador, false), selado, nil)
	if err != nil {
		aberto, err = l.aead.Open(nil, nonce(l.contador, true), selado, nil)
		if err != nil {
			if l.contador == 0 {
				return ErrSenha
			}
			return ErrCortado
		}
		l.fim = true
		if _, err := l.r.ReadByte(); err != io.EOF {
			return ErrCortado
		}
	}
	l.contador++
	l.pronto = aberto
	return nil
}

func (l *leitorCifrado) Read(p []byte) (int, error) {
	for len(l.pronto) == 0 {
		if l.fim {
			return 0, io.EOF
		}
		if err := l.proximo(); err != nil {
			return 0, err
		}
	}
	n := copy(p, l.pronto)
	l.pronto = l.pronto[n:]
	return n, nil
}

// TemSenha lê só o cabeçalho.
func TemSenha(r io.Reader) (bool, error) {
	cab := make([]byte, len(magia)+2)
	if _, err := io.ReadFull(r, cab); err != nil || string(cab[:len(magia)]) != magia {
		return false, ErrNaoEPacote
	}
	return cab[len(magia)+1] == comSenha, nil
}

// Ler confere o cabeçalho e devolve o conteúdo (já decifrado com a senha).
func Ler(r io.Reader, senha string) (io.Reader, error) {
	br := bufio.NewReaderSize(r, tamPedaco+64)
	cab := make([]byte, len(magia)+2)
	if _, err := io.ReadFull(br, cab); err != nil || string(cab[:len(magia)]) != magia {
		return nil, ErrNaoEPacote
	}
	if cab[len(magia)] != versaoFormato {
		return nil, fmt.Errorf("pacote de uma versão mais nova da Colmeia (formato %d)", cab[len(magia)])
	}
	switch cab[len(magia)+1] {
	case semSenha:
		return br, nil
	case comSenha:
	default:
		return nil, ErrNaoEPacote
	}
	if senha == "" {
		return nil, ErrPedeSenha
	}
	resto := make([]byte, 17)
	if _, err := io.ReadFull(br, resto); err != nil {
		return nil, ErrCortado
	}
	n := int(resto[0])
	if n < 10 || n > 22 {
		return nil, ErrNaoEPacote
	}
	k, err := chave(senha, resto[1:], n)
	if err != nil {
		return nil, err
	}
	aead, err := chacha20poly1305.New(k)
	if err != nil {
		return nil, err
	}
	l := &leitorCifrado{r: br, aead: aead}
	// Abre o primeiro pedaço já: senha errada aparece aqui, não no meio.
	if err := l.proximo(); err != nil {
		return nil, err
	}
	return l, nil
}
