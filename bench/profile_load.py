import cProfile
from io import BytesIO
from run import fixture
import rustmido

data = fixture(50000)
def load():
    return rustmido.MidiFile(file=BytesIO(data))
cProfile.run("for _ in range(100): load()", sort="tottime")
cProfile.run("list(load().tracks[0])", sort="tottime")

